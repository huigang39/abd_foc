use libloading::Library;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{ffi::c_void, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Firmware {
    pub library: PathBuf,
    pub sha256: String,
    pub fingerprint: String,
    pub parameters: Value,
    pub project: Value,
    pub source_identity: Value,
}
impl Firmware {
    pub fn effort_unit(&self) -> &'static str {
        if self.parameters["config"]["torque_calibration"]["count"]
            .as_u64()
            .unwrap_or(0)
            > 0
        {
            "N·m"
        } else {
            "A"
        }
    }
    pub fn supports(&self, mode: crate::simulator::ControlMode) -> bool {
        self.parameters["config"]["supported_modes"]
            .as_u64()
            .unwrap_or(0)
            & (1u64 << mode.index())
            != 0
    }
    pub fn speed_enabled(&self) -> bool {
        self.parameters["speedEnabled"] == true
    }
    pub fn period(&self) -> f64 {
        self.parameters["config"]["sample_period_us"]
            .as_f64()
            .unwrap_or(f64::NAN)
            * 1e-6
    }
}
#[repr(C)]
pub(crate) struct Input {
    pub phase: [f32; 3],
    pub bus: f32,
    pub motor_angle: f32,
    pub output_angle: f32,
    pub motor_temperature: f32,
    pub inverter_temperature: f32,
    pub load: f32,
    pub target: f32,
    pub forced_angle: f32,
    pub now_us: u32,
    pub mode: u32,
    pub flags: u32,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(crate) struct Output {
    pub duty: [f32; 3],
    pub id: f32,
    pub iq: f32,
    pub iq_reference: f32,
    pub speed: f32,
    pub faults: u32,
    pub warnings: u32,
    pub flags: u32,
}
type Step = unsafe extern "C" fn(*mut c_void, *const Input, *mut Output);
type Destroy = unsafe extern "C" fn(*mut c_void);
pub(crate) struct NativeFirmware {
    state: std::ptr::NonNull<c_void>,
    step: Step,
    destroy: Destroy,
    _library: Library,
}
impl NativeFirmware {
    pub fn load(binding: &Firmware, prealigned: bool) -> Result<Self, String> {
        let bytes = std::fs::read(&binding.library)
            .map_err(|e| format!("仿真固件不可用，请重新构建：{e}"))?;
        if format!("{:x}", Sha256::digest(&bytes)) != binding.sha256 {
            return Err("仿真固件校验失败，请重新构建。".into());
        }

        unsafe {
            let library = Library::new(&binding.library).map_err(|e| e.to_string())?;
            let abi = library
                .get::<unsafe extern "C" fn() -> u32>(b"abd_sim_abi\0")
                .map_err(|e| e.to_string())?;
            if abi() != 2 {
                return Err("仿真固件接口版本不匹配。".into());
            }
            let create = *library
                .get::<unsafe extern "C" fn(u32) -> *mut c_void>(b"abd_sim_create\0")
                .map_err(|e| e.to_string())?;
            let step = *library
                .get::<Step>(b"abd_sim_step\0")
                .map_err(|e| e.to_string())?;
            let destroy = *library
                .get::<Destroy>(b"abd_sim_destroy\0")
                .map_err(|e| e.to_string())?;
            let state = std::ptr::NonNull::new(create(u32::from(prealigned)))
                .ok_or("固件控制链初始化失败。")?;
            Ok(Self {
                state,
                step,
                destroy,
                _library: library,
            })
        }
    }
    pub fn step(&mut self, input: &Input) -> Output {
        let mut output = Output::default();

        unsafe { (self.step)(self.state.as_ptr(), input, &mut output) };
        output
    }
}
impl Drop for NativeFirmware {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.state.as_ptr()) };
    }
}
