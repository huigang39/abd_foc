use rtcore::{Issue, Section};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Project,
    Operation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperationPanel {
    Connection,
    Calibration,
    Zero,
    Variables,
    Recording,
}

impl OperationPanel {
    pub fn title(self) -> &'static str {
        match self {
            Self::Connection => rtcore::tr!("navigation.communication"),
            Self::Calibration => rtcore::tr!("operation.calibration"),
            Self::Zero => rtcore::tr!("operation.zero"),
            Self::Variables => rtcore::tr!("operation.variables"),
            Self::Recording => rtcore::tr!("operation.recording"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Selection,
    Hardware,
    Algorithm,
    Application,
    Build,
}

impl Step {
    pub const ALL: [Self; 5] = [
        Self::Selection,
        Self::Hardware,
        Self::Algorithm,
        Self::Application,
        Self::Build,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Selection => rtcore::tr!("project.selection"),
            Self::Hardware => rtcore::tr!("project.hardware"),
            Self::Algorithm => rtcore::tr!("project.algorithm"),
            Self::Application => rtcore::tr!("project.application"),
            Self::Build => rtcore::tr!("project.build"),
        }
    }

    pub fn modules(self) -> &'static [ConfigModule] {
        use ConfigModule::*;
        match self {
            Self::Selection | Self::Build => &[],
            Self::Hardware => &[Drivers],
            Self::Algorithm => &[Current, Modulation, Observer, Filter, Compensator],
            Self::Application => &[Scheduler, State, Control, Communication, Calibration, Fault],
        }
    }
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
pub enum ProjectWindow {
    Info,
    Actuator,
    Driver,
    Module(ConfigModule),
    Build,
}

impl ProjectWindow {
    pub fn title(self) -> &'static str {
        match self {
            Self::Info => rtcore::tr!("project.info"),
            Self::Actuator => rtcore::tr!("selection.actuator"),
            Self::Driver => rtcore::tr!("selection.driver"),
            Self::Module(module) => module.title(),
            Self::Build => rtcore::tr!("project.build"),
        }
    }

    pub fn all() -> Vec<Self> {
        let mut windows = vec![Self::Info, Self::Actuator, Self::Driver];
        for step in Step::ALL {
            windows.extend(step.modules().iter().copied().map(Self::Module));
        }
        windows.push(Self::Build);
        windows
    }
}

pub fn issue_route(issue: &Issue) -> (Step, Option<ConfigModule>) {
    use ConfigModule::*;
    if let Some(module) = Step::ALL
        .iter()
        .flat_map(|step| step.modules())
        .find(|module| module.id() == issue.field)
    {
        let step = Step::ALL
            .into_iter()
            .find(|step| step.modules().contains(module))
            .unwrap();
        return (step, Some(*module));
    }
    let module = match issue.section {
        Section::Overview | Section::Target | Section::Motor => return (Step::Selection, None),
        Section::Power => Drivers,

        Section::Feedback => {
            if matches!(issue.field, "feedback.domain" | "feedback.output_bits") {
                Observer
            } else {
                Drivers
            }
        }
        Section::Control => match issue.field {
            "control.divider" => Scheduler,
            "control.speed_pi" => Control,
            "control.pll" => Observer,
            "control.duty" => Modulation,
            _ => Current,
        },
        Section::Safety => {
            if issue.field == "safety.calibration_current" {
                Calibration
            } else {
                Fault
            }
        }
        Section::Communication => Communication,
        Section::Build | Section::Debug | Section::Scope => return (Step::Build, None),
    };
    let step = Step::ALL
        .into_iter()
        .find(|s| s.modules().contains(&module))
        .unwrap();
    (step, Some(module))
}
