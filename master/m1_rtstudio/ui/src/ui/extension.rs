use crate::ui::state::StudioCtx;
use nsh_core::prelude::AnyElement;
use serde_json::{Map, Value};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureTarget {
    pub dir: PathBuf,
    pub prefix: String,
    pub label: String,
}

pub struct Panel {
    pub kind: &'static str,
    pub render: fn(&StudioCtx, &Value) -> AnyElement,
    pub active: Option<fn(&Value) -> bool>,
    pub toggle: Option<fn(&StudioCtx)>,
}

pub struct Axis {
    pub id: &'static str,
    pub label: &'static str,
    pub channels: &'static [&'static str],
}

pub struct Diagnostics {
    pub decorate: fn(&mut Value),
    pub changed: fn(&Value, &Value) -> bool,
    pub build: fn(&Value, &Value) -> Value,
}

pub type ModalSectionFn = Box<dyn Fn(&StudioCtx) -> Option<AnyElement>>;
pub type CustomActionFn = fn(&StudioCtx, &Value) -> Result<Value, String>;

#[derive(Clone, Copy)]
pub struct Updates {
    pub root_file: &'static str,
    pub installed_base: fn() -> Option<PathBuf>,
    pub ready: fn(bool),
    pub modal_section: fn() -> ModalSectionFn,
}

pub struct Extension {
    pub template: &'static str,
    pub template_pages: &'static [(&'static str, &'static str)],
    pub template_path: &'static str,
    pub validate_project: fn(&Value) -> bool,
    pub sync_operations: &'static [&'static str],
    pub connection_prompt: Option<fn(&StudioCtx) -> AnyElement>,
    pub task_prompt: Option<fn(&StudioCtx) -> AnyElement>,
    pub developer_prompt: Option<fn(&StudioCtx) -> AnyElement>,
    pub before_exit_developer: Option<fn(&StudioCtx) -> bool>,
    pub tab_icon: fn(&str) -> Option<&'static str>,
    pub icon_alias: fn(&str) -> Option<&'static str>,
    pub panels: &'static [Panel],
    pub axes: &'static [Axis],
    pub dynamic_panel: fn(&str) -> Option<Value>,
    pub bind: fn(&StudioCtx),
    pub snapshot: fn(&StudioCtx, &Value, &mut Value),
    pub custom_action: Option<CustomActionFn>,
    pub fast_fields: &'static [&'static str],
    pub project_fast: fn(&Value, &mut Map<String, Value>),
    pub diagnostics: Option<Diagnostics>,
    pub updates: Option<Updates>,
    pub capture_target: Option<fn(&StudioCtx) -> Option<CaptureTarget>>,
    pub on_capture_saved: Option<fn(&StudioCtx, &Path)>,
    pub sdo_curve_renderer: Option<fn(&StudioCtx, &Value, bool, bool) -> AnyElement>,
}

impl Extension {
    pub const EMPTY: Self = Self {
        template: r#"{"schema":"rtstudio-workbench/v1","schemaVersion":1,"workspaces":[]}"#,
        template_pages: &[],
        template_path: "",
        validate_project: |_| false,
        sync_operations: &[],
        connection_prompt: None,
        task_prompt: None,
        developer_prompt: None,
        before_exit_developer: None,
        tab_icon: |_| None,
        icon_alias: |_| None,
        panels: &[],
        axes: &[],
        dynamic_panel: |_| None,
        bind: |_| {},
        snapshot: |_, _, _| {},
        custom_action: None,
        fast_fields: &[],
        project_fast: |_, _| {},
        diagnostics: None,
        updates: None,
        capture_target: None,
        on_capture_saved: None,
        sdo_curve_renderer: None,
    };

    pub fn panel(&self, kind: &str) -> Option<&'static Panel> {
        self.panels.iter().find(|panel| panel.kind == kind)
    }
}

static EXTENSION: OnceLock<&'static Extension> = OnceLock::new();

pub fn install(extension: &'static Extension) {
    let selected = EXTENSION.get_or_init(|| extension);
    assert!(
        std::ptr::eq(*selected, extension),
        "A different workbench is already installed"
    );
}

pub fn current() -> &'static Extension {
    #[cfg(test)]
    if let Some(overridden) = TEST_OVERRIDE.with(std::cell::Cell::get) {
        return overridden;
    }
    EXTENSION.get().copied().unwrap_or(&DEFAULT)
}

#[cfg(test)]
thread_local! {
    static TEST_OVERRIDE: std::cell::Cell<Option<&'static Extension>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub fn with_test_default<R>(f: impl FnOnce() -> R) -> R {
    struct Guard(Option<&'static Extension>);
    impl Drop for Guard {
        fn drop(&mut self) {
            TEST_OVERRIDE.with(|slot| slot.set(self.0));
        }
    }
    let prev = TEST_OVERRIDE.with(|slot| slot.replace(Some(&DEFAULT)));
    let _guard = Guard(prev);
    f()
}

#[cfg(not(test))]
static DEFAULT: Extension = Extension::EMPTY;

#[cfg(test)]
static DEFAULT: Extension = Extension {
    validate_project: |doc| doc["schema"] == "sample/v1" && doc["name"].is_string(),
    panels: &[Panel {
        kind: "test_player",
        render: |_, _| unreachable!(),
        active: None,
        toggle: Some(|_| {}),
    }],
    axes: &[
        Axis {
            id: "motor",
            label: "A",
            channels: &[
                "motor_position_rad",
                "rx_motor_position_rad",
                "cmd_motor_position_rad",
            ],
        },
        Axis {
            id: "output",
            label: "B",
            channels: &[
                "output_position_rad",
                "rx_output_position_rad",
                "cmd_output_position_rad",
            ],
        },
    ],
    ..Extension::EMPTY
};
