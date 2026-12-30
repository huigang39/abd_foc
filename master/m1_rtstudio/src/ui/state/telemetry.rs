use super::*;

pub fn with_tracked_data<R>(
    ctx: &StudioCtx,
    track_fast_link: bool,
    track_scope: bool,
    f: impl FnOnce(&DataContext<'_>) -> R,
) -> R {
    let wb = ctx.workbench.get();
    let code = ctx.code_state.get();
    let lf = ctx.link_full.get();
    let lfast = if track_fast_link {
        ctx.link_fast.get()
    } else {
        ctx.link_fast.get_untracked()
    };
    let sc = if track_scope {
        ctx.scope_frame.get()
    } else {
        ctx.scope_frame.get_untracked()
    };
    let ui = ctx.ui_state.get();
    let dc = DataContext {
        code: &code,
        link_full: &lf,
        link_fast: &lfast,
        scope: &sc,
        ui: &ui,
        aliases: &wb["aliases"],
    };
    f(&dc)
}

const FAST_FIELDS: &[&str] = &[
    "tool",
    "revision",
    "fullRevision",
    "connected",
    "faultResetPending",
    "deviceSn",
    "mcuUid",
    "deviceLabel",
    "deviceSessionId",
    "sessionDir",
    "recording",
    "recordingError",
    "enabled",
    "disableAvailable",
    "actualSampleHz",
    "transport",
    "deviceKind",
    "deviceCapabilities",
    "devicePanel",
    "statusSummary",
    "diagnostics",
    "communication",
    "connectionSummary",
    "txpdoValues",
    "rxpdoValues",
    "rxpdoActualValues",
    "hostCommandValues",
    "workflows",
    "logs",
    "waveforms",
    "remote",
];

pub(crate) fn path_needs_fast_link(path: &str) -> bool {
    let Some(key) = path
        .strip_prefix("$link/")
        .and_then(|tail| tail.split('/').next())
    else {
        return false;
    };
    FAST_FIELDS.contains(&key) || crate::ui::extension::current().fast_fields.contains(&key)
}

pub(crate) fn template_needs_fast_link(template: &str) -> bool {
    if !template.contains("{{") {
        return path_needs_fast_link(template.trim());
    }
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let token = after[..end].trim();
        let path_part = token.split_once(':').map_or(token, |(p, _)| p.trim());
        if path_needs_fast_link(path_part) {
            return true;
        }
        rest = &after[end + 2..];
    }
    false
}

pub(super) fn fast_patch(state: &Value) -> Value {
    if state.get("sdoEntries").is_none() {
        return state.clone();
    }
    let mut patch = serde_json::Map::new();
    for &key in FAST_FIELDS {
        if let Some(value) = state.get(key) {
            patch.insert(key.into(), value.clone());
        }
    }
    (crate::ui::extension::current().project_fast)(state, &mut patch);
    Value::Object(patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracking_follows_projected_fields_and_does_not_match_prefix_collisions() {
        for key in FAST_FIELDS {
            assert!(path_needs_fast_link(&format!("$link/{key}/nested")));
        }
        assert!(!path_needs_fast_link("$link/connectedOld"));
        assert!(!path_needs_fast_link("$code/connected"));
        assert!(!path_needs_fast_link("$link/sdoEntries"));
        assert_eq!(
            fast_patch(&json!({"sdoEntries":[],"connected":false})),
            json!({"connected":false})
        );
    }
}
