use rtcore::Section;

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
        match self {
            Self::Drivers => rtcore::tr!("hardware.drivers"),
            Self::Current => rtcore::tr!("algorithm.current_loop"),
            Self::Modulation => rtcore::tr!("algorithm.modulation"),
            Self::Observer => rtcore::tr!("algorithm.observer"),
            Self::Filter => rtcore::tr!("algorithm.filter"),
            Self::Compensator => rtcore::tr!("algorithm.compensation"),
            Self::Scheduler => rtcore::tr!("application.scheduler"),
            Self::State => rtcore::tr!("application.state_machine"),
            Self::Control => rtcore::tr!("application.control_loops"),
            Self::Communication => rtcore::tr!("application.protocol"),
            Self::Calibration => rtcore::tr!("operation.calibration"),
            Self::Fault => rtcore::tr!("application.safety"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfigPage {
    Overview,
    Actuator,
    Driver,
    Module(ConfigModule),
    Build,
    Parameters,
}

impl ConfigPage {
    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => rtcore::tr!("project.overview"),
            Self::Actuator => rtcore::tr!("selection.actuator"),
            Self::Driver => rtcore::tr!("selection.driver"),
            Self::Module(module) => module.title(),
            Self::Build => rtcore::tr!("project.build"),
            Self::Parameters => "配参",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Overview => rtcore::tr!("page.overview_description"),
            Self::Actuator => rtcore::tr!("page.actuator_description"),
            Self::Driver => rtcore::tr!("page.driver_description"),
            Self::Module(_) => "",
            Self::Build => rtcore::tr!("page.build_description"),
            Self::Parameters => "",
        }
    }
}

pub fn nav_groups() -> Vec<(&'static str, Vec<ConfigPage>)> {
    use ConfigModule::*;
    vec![
        (rtcore::tr!("nav.project"), vec![ConfigPage::Overview]),
        (
            rtcore::tr!("project.selection"),
            vec![ConfigPage::Actuator, ConfigPage::Driver],
        ),
        (
            rtcore::tr!("project.algorithm"),
            [Current, Modulation, Observer, Filter, Compensator]
                .map(ConfigPage::Module)
                .to_vec(),
        ),
        (
            rtcore::tr!("project.application"),
            [Scheduler, State, Control, Communication, Calibration, Fault]
                .map(ConfigPage::Module)
                .to_vec(),
        ),
        (rtcore::tr!("project.build"), vec![ConfigPage::Build]),
        ("配参", vec![ConfigPage::Parameters]),
    ]
}

pub fn page_for_module(module: ConfigModule) -> ConfigPage {
    match module {
        ConfigModule::Drivers => ConfigPage::Driver,
        other => ConfigPage::Module(other),
    }
}

pub fn page_for_issue(section: Section, field: &str) -> ConfigPage {
    use ConfigModule::*;
    if let Some(module) = ALL_MODULES.iter().find(|module| module.id() == field) {
        return page_for_module(*module);
    }
    match section {
        Section::Overview => ConfigPage::Overview,
        Section::Target | Section::Power => ConfigPage::Driver,
        Section::Motor => ConfigPage::Actuator,
        Section::Feedback => {
            if matches!(field, "feedback.domain" | "feedback.output_bits") {
                ConfigPage::Module(Observer)
            } else {
                ConfigPage::Driver
            }
        }
        Section::Control => match field {
            "control.divider" => ConfigPage::Module(Scheduler),
            "control.speed_pi" => ConfigPage::Module(Control),
            "control.pll" => ConfigPage::Module(Observer),
            "control.duty" => ConfigPage::Module(Modulation),
            _ => ConfigPage::Module(Current),
        },
        Section::Safety => {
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
    Zero,
}

impl OperationTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Telemetry => rtcore::tr!("operation.telemetry"),
            Self::Calibration => rtcore::tr!("operation.calibration"),
            Self::Zero => rtcore::tr!("operation.zero"),
        }
    }
}
