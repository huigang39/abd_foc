use abd_core::Section;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Configure,
    Simulate,
    Operate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfigModule {
    Drivers,
    Current,
    Modulation,
    Observer,
    Filter,
    Compensator,
    Scheduler,
    State,
    Control,
    Communication,
    Calibration,
    Fault,
}

pub const ALL_MODULES: [ConfigModule; 12] = [
    ConfigModule::Drivers,
    ConfigModule::Current,
    ConfigModule::Modulation,
    ConfigModule::Observer,
    ConfigModule::Filter,
    ConfigModule::Compensator,
    ConfigModule::Scheduler,
    ConfigModule::State,
    ConfigModule::Control,
    ConfigModule::Communication,
    ConfigModule::Calibration,
    ConfigModule::Fault,
];

impl ConfigModule {
    pub fn id(self) -> &'static str {
        match self {
            Self::Drivers => "bsp-drivers",
            Self::Current => "alg-current",
            Self::Modulation => "alg-modulation",
            Self::Observer => "alg-observer",
            Self::Filter => "alg-filter",
            Self::Compensator => "alg-compensator",
            Self::Scheduler => "app-scheduler",
            Self::State => "app-state",
            Self::Control => "app-control",
            Self::Communication => "app-communication",
            Self::Calibration => "app-calibration",
            Self::Fault => "app-fault",
        }
    }

    pub fn title(self) -> &'static str {
        if self == Self::Drivers {
            abd_core::tr!("hardware.drivers")
        } else {
            abd_core::module_layout::page_for_module(self.id())
                .expect("configuration page")
                .title()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfigPage {
    Overview,
    Actuator,
    Board,
    Module(ConfigModule),
    Build,
    Parameters,
}

impl ConfigPage {
    pub fn icon(self) -> crate::toolkit::IconName {
        use crate::toolkit::IconName as I;
        match self {
            Self::Overview => I::Home,
            Self::Actuator => I::Gear,
            Self::Board => I::Cpu,
            Self::Build => I::Wrench,
            Self::Parameters => I::Settings,
            Self::Module(module) => match module {
                ConfigModule::Drivers => I::Usb,
                ConfigModule::Current => I::Zap,
                ConfigModule::Modulation => I::Sigma,
                ConfigModule::Observer => I::Eye,
                ConfigModule::Filter => I::Filter,
                ConfigModule::Compensator => I::Refresh,
                ConfigModule::Scheduler => I::Clock,
                ConfigModule::State => I::Diagram,
                ConfigModule::Control => I::Settings,
                ConfigModule::Communication => I::ArrowLeftRight,
                ConfigModule::Calibration => I::Locate,
                ConfigModule::Fault => I::Shield,
            },
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => abd_core::tr!("project.overview"),
            Self::Actuator => abd_core::tr!("selection.actuator"),
            Self::Board => abd_core::tr!("selection.driver"),
            Self::Module(module) => module.title(),
            Self::Build => abd_core::tr!("project.build"),
            Self::Parameters => "配参",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Overview => abd_core::tr!("page.overview_description"),
            Self::Actuator => abd_core::tr!("page.actuator_description"),
            Self::Board => abd_core::tr!("page.driver_description"),
            Self::Module(_) => "",
            Self::Build => abd_core::tr!("page.build_description"),
            Self::Parameters => "",
        }
    }
}

pub fn nav_groups() -> Vec<(&'static str, Vec<ConfigPage>)> {
    use abd_core::module_layout::{Group, PAGES};
    let modules = |group| {
        PAGES
            .iter()
            .filter(|page| page.group == group)
            .map(configuration_page)
            .collect()
    };
    vec![
        (
            abd_core::tr!("nav.project"),
            vec![
                ConfigPage::Overview,
                ConfigPage::Build,
                ConfigPage::Parameters,
            ],
        ),
        (abd_core::tr!("project.selection"), modules(Group::Hardware)),
        (abd_core::tr!("project.algorithm"), modules(Group::Algorithm)),
        (
            abd_core::tr!("project.application"),
            modules(Group::Application),
        ),
    ]
}

fn configuration_page(page: &abd_core::module_layout::Page) -> ConfigPage {
    match page.id {
        "actuator" => ConfigPage::Actuator,
        "board" => ConfigPage::Board,
        "app-params" => ConfigPage::Parameters,
        _ => ConfigPage::Module(
            *ALL_MODULES
                .iter()
                .find(|module| module.id() == page.id)
                .expect("visible configuration module"),
        ),
    }
}

pub fn page_for_issue(section: Section, field: &str) -> ConfigPage {
    use ConfigModule::*;
    if let Some(page) = abd_core::module_layout::page_for_module(field) {
        return configuration_page(page);
    }
    match section {
        Section::Overview => ConfigPage::Overview,
        Section::Target | Section::Power => ConfigPage::Board,
        Section::Motor => ConfigPage::Actuator,
        Section::Feedback => {
            if matches!(field, "feedback.domain" | "feedback.output_bits") {
                ConfigPage::Module(Observer)
            } else {
                ConfigPage::Board
            }
        }
        Section::Control => match field {
            "control.divider" => ConfigPage::Module(Current),
            "control.speed_pi" | "control.pll" => ConfigPage::Module(Control),
            "control.duty" => ConfigPage::Module(Modulation),
            _ => ConfigPage::Module(Current),
        },
        Section::Fault => {
            if field == "safety.calibration_current" {
                ConfigPage::Module(Calibration)
            } else {
                ConfigPage::Module(Fault)
            }
        }
        Section::Communication => ConfigPage::Module(Communication),
        Section::Build | Section::Debug | Section::Scope => ConfigPage::Build,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperationTab {
    Telemetry,
    Calibration,
    Gravity,
    Sound,
}

impl OperationTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Telemetry => "运动",
            Self::Calibration => abd_core::tr!("operation.calibration"),
            Self::Gravity => "重力补偿",
            Self::Sound => "MIDI",
        }
    }
}


