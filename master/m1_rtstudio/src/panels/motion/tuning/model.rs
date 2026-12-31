use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Session {
    pub(super) id: i64,
    pub(super) mode: i64,
}

impl Session {
    pub(super) fn read(state: &Value) -> Option<Self> {
        if state["connected"] != true {
            return None;
        }
        let mode = state["effectiveMode"].as_f64()?;
        (mode.fract() == 0.).then_some(Self {
            id: state["deviceSessionId"].as_i64()?,
            mode: mode as i64,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Project(i64),
    Device(Session),
}

pub(super) fn pdo_key(key: &str) -> Option<&'static str> {
    match key {
        "sdo.4302" | "sdo.4304" | "tchl.4003" => Some("pd_kp"),
        "sdo.4303" | "sdo.4305" | "tchl.4004" => Some("pd_kd"),
        "sdo.4402" | "sdo.4404" => Some("velocity_kp"),
        "sdo.4403" | "sdo.4405" => Some("velocity_ki"),
        "sdo.4503" => Some("position_kp"),
        "sdo.4203" => Some("torque_kt"),
        "sdo.4204" => Some("torque_ks"),
        "sdo.4205" => Some("torque_kv"),
        "sdo.4210" => Some("torque_limit"),
        _ => None,
    }
}

fn pdo_tuning_mode(state: &Value) -> bool {
    state["pdoTuningSupported"] == true
}

fn switch_enabled_in_profile(state: &Value, key: &str) -> bool {
    state["sdoEntries"]
        .as_array()
        .and_then(|entries| entries.iter().find(|entry| entry["id"] == key))
        .is_some_and(|entry| match &entry["value"] {
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_i64() == Some(1) || n.as_f64() == Some(1.0),
            _ => false,
        })
}

fn enable_key_active(state: &Value, key: &str, fallback_profile: bool) -> bool {
    if fallback_profile {
        switch_enabled_in_profile(state, key)
    } else {
        live_switch(state, key).is_some_and(|(_, checked)| checked)
    }
}

impl Source {
    pub(super) fn resolve(fast: &Value, full: &Value) -> Option<Self> {
        if fast["connected"] == false && full["connected"] == false {
            let mode = MotionMeta::effective_mode(full).as_f64()?;
            return (mode.fract() == 0.).then_some(Self::Project(mode as i64));
        }
        if !switches::same_device(full, fast) {
            return None;
        }
        let session = Session::read(fast)?;
        (Session::read(full) == Some(session)).then_some(Self::Device(session))
    }

    pub(super) fn mode(self) -> i64 {
        match self {
            Self::Project(mode) => mode,
            Self::Device(session) => session.mode,
        }
    }

    pub(super) fn gains(self, state: &Value, group: &Group) -> Vec<Gain> {
        self.gains_with_live_pdo(state, group, None)
    }

    pub(super) fn gains_with_live_pdo(
        self,
        state: &Value,
        group: &Group,
        fast_rxpdo: Option<&Value>,
    ) -> Vec<Gain> {
        match self {
            Self::Project(_) if group.enable_key.is_none() => {
                group_gains(&state["sdoPreview"], group, true, None)
            }
            Self::Device(session) if Session::read(state) == Some(session) => {
                if matches!(state["sdoSource"].as_str(), Some("firmware" | "coe")) {
                    if group
                        .enable_key
                        .as_deref()
                        .is_some_and(|key| !enable_key_active(state, key, false))
                    {
                        return Vec::new();
                    }
                    group_gains(&state["sdoEntries"], group, false, None)
                } else if pdo_tuning_mode(state) && state["sdoSource"] == "unsupported" {
                    if group
                        .enable_key
                        .as_deref()
                        .is_some_and(|key| !enable_key_active(state, key, true))
                    {
                        return Vec::new();
                    }
                    let rx = fast_rxpdo
                        .filter(|v| v.is_object())
                        .unwrap_or(&state["rxpdoValues"]);
                    group_gains(&state["sdoEntries"], group, true, Some(rx))
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Group {
    pub(super) label: String,
    #[serde(default)]
    modes: Vec<i64>,
    keys: Vec<String>,
    #[serde(default)]
    anchors: std::collections::BTreeMap<String, f64>,
    enable_key: Option<String>,
}

impl Group {
    pub(super) fn matches(&self, mode: i64) -> bool {
        self.modes.is_empty() || self.modes.contains(&mode)
    }

    pub(super) fn parse(value: &Value) -> Vec<Self> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| serde_json::from_value::<Self>(v.clone()).ok())
            .filter(|g| !g.label.trim().is_empty() && !g.keys.is_empty())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Gain {
    pub(super) key: String,
    pub(super) pdo: Option<&'static str>,
    anchor: Option<f64>,
    pub(super) label: String,
    pub(super) unit: String,
    pub(super) value: f32,
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) disabled_only: bool,
    pub(super) preview: bool,
}

impl Gain {
    pub(super) fn read(entry: &Value) -> Option<Self> {
        Self::from_entry(entry, false, None)
    }

    fn from_entry(entry: &Value, preview: bool, pdo_live: Option<&Value>) -> Option<Self> {
        if !sdo::visible_sdo_entry(entry, preview)
            || !(entry["type"] == "f32" || (preview && entry["type"].is_null()))
            || entry["integer"] == true
        {
            return None;
        }
        let key = entry["id"].as_str()?.trim();
        let pdo = pdo_key(key);
        if pdo_live.is_some() && pdo.is_none() {
            return None;
        }
        let (min, max) = (entry["min"].as_f64()?, entry["max"].as_f64()?);
        let value = pdo_live
            .and_then(|rx| pdo.and_then(|pk| rx[pk].as_f64()))
            .filter(|v| v.is_finite() && (min..=max).contains(v))
            .or_else(|| entry["activeValue"].as_f64())
            .or_else(|| entry["value"].as_f64())?;
        if key.is_empty()
            || !(min as f32).is_finite()
            || min >= max
            || !(min..=max).contains(&value)
            || !(max as f32).is_finite()
        {
            return None;
        }
        Some(Self {
            key: key.to_owned(),
            pdo,
            anchor: None,
            label: entry["label"].as_str()?.to_owned(),
            unit: entry["unit"].as_str().unwrap_or("").replace('*', "·"),
            value: value as f32,
            min,
            max,
            disabled_only: entry["requiresDisabled"] == true,
            preview: preview && pdo_live.is_none(),
        })
    }

    pub(super) fn visual_max(&self) -> f64 {
        if self.min < 0. {
            return self.max;
        }
        let anchor = if self.value > 0. {
            f64::from(self.value)
        } else {
            self.anchor
                .filter(|v| v.is_finite() && *v > 0.)
                .unwrap_or(2.)
        };
        let span = anchor * 2.5;
        let decade = 10_f64.powf(span.log10().floor());
        let nice = [1., 2., 5., 10.]
            .into_iter()
            .find(|m| m * decade >= span)
            .unwrap_or(10.);
        (nice * decade).min(self.max)
    }

    #[cfg(test)]
    pub(super) fn change(&self, draft: f64) -> Option<Change> {
        let value = draft as f32;
        (!self.preview && value != self.value && (self.min..=self.max).contains(&draft)).then(
            || Change {
                key: self.key.clone(),
                previous: self.value,
                value,
            },
        )
    }
}

pub(super) fn available_groups(state: &Value, groups: &[Group], source: Source) -> Vec<usize> {
    groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.matches(source.mode()) && !source.gains(state, group).is_empty())
        .map(|(i, _)| i)
        .collect()
}

fn group_gains(
    entries: &Value,
    group: &Group,
    preview: bool,
    pdo_live: Option<&Value>,
) -> Vec<Gain> {
    let Some(entries) = entries.as_array() else {
        return vec![];
    };
    let mut seen = std::collections::BTreeSet::new();
    group
        .keys
        .iter()
        .filter(|key| seen.insert(*key))
        .filter_map(|key| {
            let entry = entries.iter().find(|v| v["id"] == *key)?;
            let mut gain = Gain::from_entry(entry, preview, pdo_live)?;
            gain.anchor = group.anchors.get(key).copied();
            Some(gain)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Change {
    pub(super) key: String,
    pub(super) previous: f32,
    pub(super) value: f32,
}

impl Change {
    pub(super) fn request(&self, session: Session) -> Value {
        json!({"key": self.key, "value":self.value, "expectedValue":self.previous, "temporary":true,
            "expectedSessionId":session.id, "expectedMode":session.mode})
    }

    pub(super) fn confirmed(&self, reply: &Value, session: Session) -> bool {
        if Session::read(reply) != Some(session)
            || !matches!(reply["sdoSource"].as_str(), Some("firmware" | "coe"))
        {
            return false;
        }
        let Some(entry) = reply["sdoEntries"]
            .as_array()
            .and_then(|entries| entries.iter().find(|v| v["id"] == self.key))
        else {
            return false;
        };
        let Some(gain) = Gain::read(entry) else {
            return false;
        };
        let step = entry["step"]
            .as_f64()
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(0.0) as f32;
        if step > 0.0 {
            (gain.value - self.value).abs() <= step * 0.6
        } else {
            gain.value == self.value
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        let mut state = json!({
            "connected": true, "deviceSessionId":1234, "sdoSource":"firmware",
            "pdoTuningSupported": true, "effectiveMode":9.0, "deviceSn":"2",
            "sdoEntries":[], "rxpdoValues":{}
        });
        for (id, label, value) in [
            (0x4203, "Kt", 1.),
            (0x4204, "Ks", 0.006),
            (0x4205, "Kv", 30.),
            (0x4404, "Kp", 5.),
            (0x4405, "Ki", 10.),
            (0x4503, "Kp", 4.),
            (0x4302, "Kp", 20.),
            (0x4303, "Kd", 0.1),
            (0x4210, "力矩限幅", 50.),
        ] {
            state["sdoEntries"].as_array_mut().unwrap().push(json!({
                "sdoId":id,"id":format!("sdo.{id:04X}"),"label":label,
                "type":"f32","min":0.0,"max":1000.0,"value":value,
                "writable":true,"preview":false,"requiresDisabled":false
            }));
        }
        state["sdoEntries"].as_array_mut().unwrap().push(json!({
            "id":"sdo.4202", "type":"bool", "value":1, "writable":true, "preview":false
        }));
        state
    }

    fn gains(state: &Value, group: &Group) -> Vec<Gain> {
        Source::resolve(state, state).unwrap().gains(state, group)
    }

    #[test]
    fn groups_with_an_enable_key_follow_the_actual_switch() {
        let groups = groups();
        let mut state = sample();
        let visible = |s: &Value| available_groups(s, &groups, Source::resolve(s, s).unwrap());
        assert_eq!(visible(&state), [1, 3]);
        let index = state["sdoEntries"].as_array().unwrap().len() - 1;
        state["sdoEntries"][index]["value"] = json!(0);
        assert_eq!(visible(&state), [1]);
        state["effectiveMode"] = json!(8);
        assert_eq!(visible(&state), [0, 1]);
        state["effectiveMode"] = json!(10);
        assert!(visible(&state).is_empty());
        state["sdoEntries"][index]["value"] = json!(true);
        assert_eq!(visible(&state), [3]);
        state["sdoEntries"][index]["preview"] = json!(true);
        assert!(visible(&state).is_empty());
        state["sdoEntries"].as_array_mut().unwrap().pop();
        assert!(visible(&state).is_empty());
        state["connected"] = json!(false);
        state["sdoPreview"] = sample()["sdoEntries"].clone();
        for row in state["sdoPreview"].as_array_mut().unwrap() {
            row["preview"] = json!(true);
            row["writable"] = json!(false);
        }
        assert!(visible(&state).is_empty());
        state["effectiveMode"] = json!(9);
        assert_eq!(visible(&state), [1]);
    }

    #[test]
    fn pdo_only_transports_expose_live_pdo_gains_from_profile_and_rxpdo() {
        let groups = groups();
        let mut state = sample();
        state["sdoSource"] = json!("unsupported");
        state["pdoTuningSupported"] = json!(true);
        for row in state["sdoEntries"].as_array_mut().unwrap() {
            row["preview"] = json!(true);
            row["writable"] = json!(false);
        }
        state["rxpdoValues"] = json!({"velocity_kp": 8.5, "torque_kt": 2.25});

        let velocity = gains(&state, &groups[1]);
        assert_eq!(velocity.len(), 2);
        assert_eq!(velocity[0].pdo, Some("velocity_kp"));
        assert_eq!(velocity[0].value, 8.5);
        assert!(!velocity[0].preview);
        assert_eq!(velocity[1].value, 10.0);

        let torque = gains(&state, &groups[3]);
        assert_eq!(torque.len(), 3);
        assert_eq!(torque[0].value, 2.25);

        state["pdoTuningSupported"] = json!(false);
        assert!(gains(&state, &groups[1]).is_empty());
    }

    #[cfg(feature = "rtcode")]
    #[test]
    fn offline_csv_and_csp_use_current_project_values_and_banks() {
        let dir = crate::project_profiles::yita_dir();
        let root = dir.parent().unwrap().parent().unwrap().to_owned();
        let mut project = rtcode::service::ProjectService::new(root, None).unwrap();
        let mut raw: Value =
            serde_json::from_slice(&std::fs::read(dir.join("YITA_100P_C.rtcode.json")).unwrap())
                .unwrap();
        let groups = groups();
        let fast = json!({"connected":false});
        let full = json!({"connected":false, "modeOptions":[{"value":9}]});
        let source = Source::resolve(&fast, &full).unwrap();
        assert_eq!(source, Source::Project(9));
        for kp in [7.25, 3.5] {
            let params = &mut raw["firmware"]["modules"]["algo-control"]["parameters"];
            params["velocityKp"] = json!(kp);
            params["velocityKi"] = json!(10.);
            project.configuration = rtcode::project_schema::expand_project(&raw);
            let code = project.build_project_state();
            assert_eq!(available_groups(&code, &groups, source), [1]);
            assert_eq!(available_groups(&code, &groups, Source::Project(8)), [0, 1]);
            let velocity = source.gains(&code, &groups[1]);
            assert_eq!(
                velocity
                    .iter()
                    .map(|g| (g.label.as_str(), g.value))
                    .collect::<Vec<_>>(),
                [("Kp", kp as f32), ("Ki", 10.)]
            );
            assert!(velocity.iter().all(|g| g.preview && g.change(4.).is_none()));
        }
    }

    #[test]
    fn connection_changes_keep_live_and_project_values_separate() {
        let groups = groups();
        let mut state = sample();
        let live = Source::resolve(&state, &state).unwrap();
        let mut offline = state.clone();
        offline["connected"] = json!(false);
        let project = Source::resolve(&offline, &offline).unwrap();
        assert_eq!(project, Source::Project(9));
        assert!(Source::resolve(&state, &offline).is_none());
        assert!(Source::resolve(&offline, &state).is_none());
        assert!(project.gains(&offline, &groups[1]).is_empty());
        assert!(live.gains(&offline, &groups[1]).is_empty());
        let mut row = state["sdoEntries"][3].clone();
        row["writable"] = json!(false);
        row["preview"] = json!(true);
        row["value"] = json!(12.);
        state["sdoPreview"] = json!([row]);
        assert_eq!(project.gains(&state, &groups[1])[0].value, 12.);
        assert_eq!(live.gains(&state, &groups[1])[0].value, 5.);
        state["sdoSource"] = json!("pending");
        assert!(live.gains(&state, &groups[1]).is_empty());
        state["sdoSource"] = json!("firmware");
        state["deviceSessionId"] = json!(32);
        assert!(live.gains(&state, &groups[1]).is_empty());
        assert!(Source::resolve(&sample(), &state).is_none());
        for (key, value) in [
            ("writable", json!(true)),
            ("hidden", json!(true)),
            ("preview", json!(false)),
            ("integer", json!(true)),
            ("type", json!("bool")),
            ("phase", json!("reboot")),
        ] {
            let mut invalid = state.clone();
            invalid["sdoPreview"][0][key] = value;
            assert!(project.gains(&invalid, &groups[1]).is_empty());
        }
    }

    #[test]
    fn tuning_tracks_motion_modes_and_the_advertised_bank() {
        let s = sample();
        let groups = groups();
        let labels = |mode| {
            groups
                .iter()
                .filter(|g| g.matches(mode))
                .map(|g| g.label.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(8), ["位置环", "速度环", "力矩环"]);
        assert_eq!(labels(9), ["速度环", "力矩环"]);
        assert_eq!(labels(-128), ["PD 环", "力矩环"]);
        assert_eq!(labels(10), ["力矩环"]);
        assert!(labels(6).is_empty());
        assert_eq!(
            gains(&s, &groups[1])
                .iter()
                .map(|g| g.key.as_str())
                .collect::<Vec<_>>(),
            ["sdo.4404", "sdo.4405"]
        );
        assert_eq!(gains(&s, &groups[0]).len(), 1);
        assert_eq!(gains(&s, &groups[2]).len(), 2);
        assert_eq!(gains(&s, &groups[3]).len(), 3);
    }

    #[test]
    fn tabs_follow_live_banks_and_velocity_only_exposes_kp_and_ki() {
        let groups = groups();
        let mut s = sample();
        let visible = |s: &mut Value, mode: i64| {
            s["effectiveMode"] = json!(mode);
            available_groups(s, &groups, Source::resolve(s, s).unwrap())
        };
        assert_eq!(visible(&mut s, 8), [0, 1, 3]);
        assert_eq!(visible(&mut s, 9), [1, 3]);
        assert_eq!(visible(&mut s, -128), [2, 3]);
        assert_eq!(visible(&mut s, 10), [3]);
        for entry in s["sdoEntries"].as_array_mut().unwrap() {
            match entry["id"].as_str().unwrap() {
                "sdo.4404" => entry["id"] = json!("sdo.4402"),
                "sdo.4405" => entry["id"] = json!("sdo.4403"),
                "sdo.4503" => entry["writable"] = json!(false),
                _ => {}
            }
        }
        assert_eq!(visible(&mut s, 8), [1, 3]);
        assert_eq!(
            gains(&s, &groups[1])
                .iter()
                .map(|g| g.label.as_str())
                .collect::<Vec<_>>(),
            ["Kp", "Ki"]
        );
    }

    fn groups() -> Vec<Group> {
        fn panel(v: &Value) -> Option<&Value> {
            match v {
                Value::Object(obj) if v["kind"] == "motion_command_panel" => obj.get("tuning"),
                Value::Object(obj) => obj.values().find_map(panel),
                Value::Array(a) => a.iter().find_map(panel),
                _ => None,
            }
        }
        let template: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../workbench/pages/operate_control.json"
        )))
        .unwrap();
        Group::parse(panel(&template).unwrap())
    }

    #[test]
    fn arbitrary_keys_modes_and_signed_ranges_follow_the_template() {
        let groups = Group::parse(
            &json!([{"label":"Bias","modes":[77],"keys":["x.bias","x.bias","missing"]}]),
        );
        let mut s = sample();
        s["sdoEntries"][0]["id"] = json!("x.bias");
        s["sdoEntries"][0]["min"] = json!(-1000.);
        assert!(groups[0].matches(77));
        assert!(!groups[0].matches(9));
        let params = gains(&s, &groups[0]);
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].pdo, None);
        assert_eq!(params[0].change(-0.2).unwrap().key, "x.bias");
        assert!(Group::parse(&Value::Null).is_empty());
    }

    #[test]
    fn gain_drafts_preserve_small_values_and_only_send_the_edited_parameter() {
        let state = sample();
        let session = Session::read(&state).unwrap();
        let params = gains(&state, &groups()[3]);
        assert!(params[1].visual_max() < 0.1);
        assert!(params[1].change(0.006).is_none());
        assert!(params[1].change(0.006001).is_some());
        assert!(params[2].visual_max() < params[2].max);
        for invalid in [-1., 1001., f64::NAN] {
            assert!(params[2].change(invalid).is_none());
        }
        let edits = params
            .iter()
            .zip([1., 0.006, 0.])
            .filter_map(|(g, v)| g.change(v))
            .collect::<Vec<_>>();
        assert_eq!(edits.len(), 1);
        assert_eq!(
            edits[0].request(session),
            json!({
                "key":"sdo.4205","value":0.0,"expectedSessionId":1234,"expectedMode":9,"expectedValue":30.0,"temporary":true
            })
        );
        assert!(!edits[0].confirmed(&state, session));
        let mut reply = state.clone();
        reply["sdoEntries"][2]["value"] = json!(0.);
        assert!(edits[0].confirmed(&reply, session));
        reply["sdoEntries"][2]["activeValue"] = json!(30.);
        assert!(!edits[0].confirmed(&reply, session));
        reply["sdoEntries"][2]["value"] = json!(17.);
        reply["sdoEntries"][2]["activeValue"] = json!(0.);
        assert!(edits[0].confirmed(&reply, session));
        for (key, val) in [
            ("connected", json!(false)),
            ("deviceSessionId", json!(1235)),
            ("effectiveMode", json!(8)),
            ("sdoSource", json!("profile")),
        ] {
            let mut stale = reply.clone();
            stale[key] = val;
            assert!(!edits[0].confirmed(&stale, session));
        }
    }

    #[test]
    fn tuning_never_exposes_unconfirmed_values_or_non_live_controls() {
        let s = sample();
        for source in ["offline", "pending", "failed", "profile"] {
            let mut preview = s.clone();
            preview["sdoSource"] = json!(source);
            assert!(gains(&preview, &groups()[3]).is_empty());
        }
        for (field, value) in [
            ("id", json!("")),
            ("preview", json!(true)),
            ("hidden", json!(true)),
            ("writable", json!(false)),
            ("type", json!("bool")),
            ("phase", json!("reboot")),
            ("value", json!(1001.)),
            ("min", json!(null)),
        ] {
            let mut entry = s["sdoEntries"][2].clone();
            entry[field] = value;
            assert!(Gain::read(&entry).is_none());
        }
    }

    #[test]
    fn coe_source_supports_custom_tchl_groups_mit_pdo_and_quantized_readback() {
        let groups = Group::parse(&json!([
            {"label": "位置环", "modes": [8], "keys": ["tchl.3500"], "anchors": {"tchl.3500": 50.0}},
            {"label": "MIT 阻抗", "modes": [-6], "keys": ["tchl.4003", "tchl.4004"]},
            {"label": "力矩环", "modes": [-6], "enableKey": "tchl.3C01", "keys": ["tchl.3C04"]}
        ]));
        let mut state = json!({
            "connected": true,
            "deviceSessionId": 42,
            "deviceSn": "TC01",
            "sdoSource": "coe",
            "pdoTuningSupported": true,
            "effectiveMode": 8.0,
            "sdoEntries": [
                {"id": "tchl.3500", "label": "KPP", "type": "f32", "step": 0.1, "min": 1.0, "max": 2000.0, "value": 50.0, "writable": true, "preview": false},
                {"id": "tchl.4003", "label": "Kp", "type": "f32", "min": 0.0, "max": 1000.0, "value": 50.0, "writable": true, "preview": false},
                {"id": "tchl.4004", "label": "Kd", "type": "f32", "min": 0.0, "max": 100.0, "value": 1.0, "writable": true, "preview": false},
                {"id": "tchl.3C01", "label": "MIT 力矩闭环开关", "type": "bool", "value": 1, "writable": true, "preview": false},
                {"id": "tchl.3C04", "label": "力矩环比例增益", "type": "f32", "step": 1.0, "min": 0.0, "max": 65535.0, "value": 200.0, "writable": true, "preview": false}
            ]
        });
        let src = Source::resolve(&state, &state).unwrap();
        assert_eq!(available_groups(&state, &groups, src), [0]);
        let kpp = src.gains(&state, &groups[0]);
        assert_eq!(kpp.len(), 1);
        assert_eq!(kpp[0].pdo, None);
        let edit = kpp[0].change(50.24).unwrap();
        let mut reply = state.clone();
        reply["sdoEntries"][0]["value"] = json!(50.2);
        assert!(edit.confirmed(&reply, Session::read(&state).unwrap()));
        reply["sdoEntries"][0]["value"] = json!(51.0);
        assert!(!edit.confirmed(&reply, Session::read(&state).unwrap()));

        state["effectiveMode"] = json!(-6.0);
        let mit_src = Source::resolve(&state, &state).unwrap();
        assert_eq!(available_groups(&state, &groups, mit_src), [1, 2]);
        let mit_gains = mit_src.gains(&state, &groups[1]);
        assert_eq!(mit_gains[0].pdo, Some("pd_kp"));
        assert_eq!(mit_gains[1].pdo, Some("pd_kd"));
        state["sdoEntries"][3]["value"] = json!(0);
        assert_eq!(available_groups(&state, &groups, mit_src), [1]);
    }

    #[test]
    fn torque_group_only_exposes_realtime_pdo_gains() {
        let groups = groups();
        let mut state = sample();
        for (id, label, value, max) in [
            (0x420C, "DOB 增益", 0.5, 1.0),
            (0x420D, "DOB 截止频率", 10.0, 99.0),
            (0x420E, "DOB 变化率限幅", 0.0, 1000.0),
            (0x420F, "DOB 力矩限幅", 30.0, 1e6),
        ] {
            state["sdoEntries"].as_array_mut().unwrap().push(json!({
                "sdoId": id, "id": format!("sdo.{id:04X}"), "label": label,
                "type": "f32", "min": 0.0, "max": max, "value": value,
                "writable": true, "preview": false, "requiresDisabled": false
            }));
        }
        let torque = gains(&state, &groups[3]);
        assert_eq!(
            torque.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
            ["sdo.4203", "sdo.4204", "sdo.4205"]
        );
        assert_eq!(torque[0].pdo, Some("torque_kt"));
        assert_eq!(torque[1].pdo, Some("torque_ks"));
        assert_eq!(torque[2].pdo, Some("torque_kv"));
    }
}
