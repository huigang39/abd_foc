use super::*;

pub(super) struct Axes<'a> {
    buffer: &'a ScopeSampleBuffer,
    primary: Option<&'a str>,
    dual: bool,
}

fn group(definition: &Value) -> Option<&str> {
    definition["axisGroup"]
        .as_str()
        .filter(|name| !name.is_empty() && *name != "generic")
        .or_else(|| {
            let unit = definition["unit"]
                .as_str()
                .filter(|name| !name.is_empty())?;
            DisplayUnits::axis_group_key(unit).or(Some(unit))
        })
}

impl<'a> Axes<'a> {
    pub(super) fn new(buffer: &'a ScopeSampleBuffer, visible: &[String], mode: &str) -> Self {
        let dual = mode == "dual";
        let primary = if dual {
            visible.iter().find_map(|id| {
                let index = buffer.channels.iter().position(|name| name == id)?;
                group(buffer.channel_defs.get(index)?)
            })
        } else {
            None
        };
        Self {
            buffer,
            primary,
            dual,
        }
    }

    pub(super) fn right(
        &self,
        id: &str,
        definition: Option<&Value>,
        style: Option<&ScopeChannelStyle>,
    ) -> bool {
        if !self.dual {
            return false;
        }
        match style.map(|s| s.y_axis.as_str()) {
            Some("right") => return true,
            Some("left") => return false,
            _ => {}
        }
        for axis in ["right", "left"] {
            if self.buffer.axis_groups[axis]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(id)))
            {
                return axis == "right";
            }
        }
        self.primary
            .zip(definition.and_then(group))
            .is_some_and(|(primary, current)| primary != current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_axes_follow_the_first_selected_group_even_with_nonstandard_units() {
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(&json!({
            "channels":["east","west","height","pressure"],
            "channelDefs":[
                {"axisGroup":"distance","unit":"km"},
                {"axisGroup":"distance","unit":"m"},
                {"axisGroup":"height","unit":"m"},
                {"unit":"kPa"}
            ]
        }));
        let axes = Axes::new(&buf, &buf.channels, "dual");
        let right = |i: usize| axes.right(&buf.channels[i], buf.channel_defs.get(i), None);
        assert!(!right(0) && !right(1) && right(2) && right(3));
        let axes = Axes::new(
            &buf,
            &["missing".into(), "height".into(), "west".into()],
            "dual",
        );
        assert!(axes.right("west", buf.channel_defs.get(1), None));
        assert!(!axes.right("height", buf.channel_defs.get(2), None));
        let left = ScopeChannelStyle {
            y_axis: "left".into(),
            ..Default::default()
        };
        assert!(!axes.right("west", buf.channel_defs.get(1), Some(&left)));
        buf.axis_groups = json!({"right":["east"]});
        assert!(Axes::new(&buf, &buf.channels, "dual").right(
            "east",
            buf.channel_defs.first(),
            None
        ));
        assert!(!Axes::new(&buf, &buf.channels, "single").right(
            "east",
            buf.channel_defs.first(),
            None
        ));
    }
}
