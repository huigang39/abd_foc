use crate::Config;
use std::ffi::c_void;
unsafe extern "C" {
    fn sim_controller_create() -> *mut c_void;
    fn sim_controller_destroy(state: *mut c_void);
    fn sim_control_current(
        state: *mut c_void,
        parameters: *const f32,
        phase: *const f32,
        angle: f32,
        reference: f32,
        bus: f32,
        dt: f32,
        spwm: i32,
        duty: *mut f32,
    ) -> i32;
    fn sim_control_speed(
        state: *mut c_void,
        parameters: *const f32,
        reference: f32,
        measured: f32,
        dt: f32,
        iq: *mut f32,
    ) -> i32;
}
pub(crate) struct Controller(std::ptr::NonNull<c_void>);
impl Controller {
    pub fn new() -> Result<Self, String> {
        // SAFETY: allocation and destruction are paired in this module; no aliases escape.
        std::ptr::NonNull::new(unsafe { sim_controller_create() })
            .map(Self)
            .ok_or_else(|| "无法分配控制器状态。".into())
    }
    pub fn speed(&mut self, cfg: &Config, reference: f64, measured: f64) -> Result<f64, String> {
        let c = &cfg.control;
        let p = [
            c.speed_kp,
            c.speed_ki,
            c.speed_kd,
            c.current_limit,
            c.max_motor_rpm * std::f64::consts::TAU / 60.0,
        ]
        .map(|v| v as f32);
        let mut iq = 0.0;
        // SAFETY: wrapper reads exactly five floats and writes one float; state is exclusively borrowed.
        let ok = unsafe {
            sim_control_speed(
                self.0.as_ptr(),
                p.as_ptr(),
                reference as f32,
                measured as f32,
                c.speed_divider as f32 / cfg.inverter.pwm_hz as f32,
                &mut iq,
            )
        };
        if ok == 0 {
            Err("固件速度环拒绝了当前输入。".into())
        } else {
            Ok(iq as f64)
        }
    }
    pub fn current(
        &mut self,
        cfg: &Config,
        phase: [f64; 3],
        angle: f64,
        reference: f64,
    ) -> Result<[f64; 3], String> {
        let c = &cfg.control;
        let m = &cfg.motor;
        let i = &cfg.inverter;
        let p = [
            c.current_kp_d,
            c.current_kp_q,
            c.current_ki,
            c.current_limit,
            f64::from(c.feedforward),
            c.angle_delay_cycles,
            m.resistance,
            m.ld,
            m.lq,
            m.flux,
            i.duty_min,
            i.duty_max,
        ]
        .map(|v| v as f32);
        let phase = phase.map(|v| v as f32);
        let mut duty = [0.5f32; 3];
        // SAFETY: all input/output arrays match the C wrapper's documented lengths.
        let ok = unsafe {
            sim_control_current(
                self.0.as_ptr(),
                p.as_ptr(),
                phase.as_ptr(),
                angle as f32,
                reference as f32,
                i.bus_voltage as f32,
                1.0 / i.pwm_hz as f32,
                i32::from(i.modulation == crate::Modulation::Spwm),
                duty.as_mut_ptr(),
            )
        };
        if ok == 0 {
            Err("固件电流环或调制器拒绝了当前输入。".into())
        } else {
            Ok(duty.map(f64::from))
        }
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        // SAFETY: this is the unique owner of the allocation created above.
        unsafe { sim_controller_destroy(self.0.as_ptr()) };
    }
}
