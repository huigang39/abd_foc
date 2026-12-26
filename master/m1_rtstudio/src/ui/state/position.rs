use crate::ui::extension::current;
use serde_json::Value;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(transparent)]
pub(crate) struct PositionView(Rc<BTreeMap<&'static str, bool>>);

impl Default for PositionView {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

impl PositionView {
    pub fn from_settings(value: &Value) -> Self {
        Self(Rc::new(
            current()
                .axes
                .iter()
                .map(|axis| (axis.id, value[axis.id].as_bool().unwrap_or_default()))
                .collect(),
        ))
    }

    pub fn axis(id: &str) -> Option<&'static str> {
        current()
            .axes
            .iter()
            .find(|axis| axis.channels.contains(&id))
            .map(|axis| axis.id)
    }

    pub fn label(id: &str) -> &str {
        current()
            .axes
            .iter()
            .find(|axis| axis.id == id)
            .map_or(id, |axis| axis.label)
    }

    pub fn set(&mut self, axis: &str, enabled: bool) -> bool {
        let Some(field) = Rc::make_mut(&mut self.0).get_mut(axis) else {
            return false;
        };
        std::mem::replace(field, enabled) != enabled
    }

    pub fn single(&self, id: &str) -> bool {
        Self::axis(id).is_some_and(|key| self.0.get(key) == Some(&true))
    }
}

pub fn single_turn(raw: f64) -> f64 {
    if !raw.is_finite() {
        return raw;
    }
    let angle = raw.rem_euclid(std::f64::consts::TAU);
    if angle == std::f64::consts::TAU || angle == 0. {
        0.
    } else {
        angle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_preferences_follow_each_shaft_across_command_and_feedback() {
        let mut view = PositionView::default();
        assert!(view.set("motor", true));
        assert!(!view.set("motor", true));
        assert!(view.single("cmd_motor_position_rad"));
        assert!(!view.single("rx_output_position_rad"));
        assert!(!view.set("voltage", true));
        assert!(!view.single("motor_velocity_rad_s"));
        assert_eq!(single_turn(-std::f64::consts::TAU), 0.);
        assert_eq!(single_turn(-0.25), std::f64::consts::TAU - 0.25);
        assert!(single_turn(f64::NAN).is_nan());
    }
}
