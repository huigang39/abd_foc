use super::{DebugInterface, LiveAttach, ffi::Jlink};

const SWD_FLOOR_KHZ: u32 = 100;
const HSS_FLOOR_HZ: u32 = 10;

pub fn speed_ladder(requested_khz: u32) -> Vec<u32> {
    let mut ladder = vec![requested_khz];
    let mut next = requested_khz / 2;
    while next >= SWD_FLOOR_KHZ {
        ladder.push(next);
        next /= 2;
    }
    ladder
}

pub fn rate_ladder(requested_hz: u32) -> Vec<u32> {
    let mut ladder = vec![requested_hz];
    if requested_hz <= HSS_FLOOR_HZ {
        return ladder;
    }
    let mut next = requested_hz / 2;
    while next > HSS_FLOOR_HZ {
        ladder.push(next);
        next /= 2;
    }
    ladder.push(HSS_FLOOR_HZ);
    ladder
}

pub fn descend<T>(
    ladder: &[u32],
    mut attempt: impl FnMut(u32) -> Result<T, String>,
) -> Result<(u32, T), String> {
    let mut last = String::from("无可用参数");
    for &value in ladder {
        match attempt(value) {
            Ok(result) => return Ok((value, result)),
            Err(error) => last = error,
        }
    }
    Err(format!("已尝试 {} 个参数, 最后错误: {last}", ladder.len()))
}

pub fn open_device_tuned(
    probe: Option<u32>,
    speed_khz: u32,
    device: &str,
    interface: DebugInterface,
) -> Result<(Jlink, u32), String> {
    open_tuned(probe, speed_khz, device, interface, None)
}

fn live_target<'a>(
    device: &'a str,
    interface: DebugInterface,
    attach: Option<&LiveAttach>,
) -> &'a str {
    const TARGETS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/live_targets.rs"));
    if interface != DebugInterface::Swd || attach.is_some() {
        return device;
    }
    TARGETS
        .iter()
        .find(|(key, _)| device.eq_ignore_ascii_case(key))
        .map_or(device, |(_, core)| *core)
}

pub fn open_device_with_attach_tuned(
    probe: Option<u32>,
    speed_khz: u32,
    device: &str,
    interface: DebugInterface,
    live_attach: Option<LiveAttach>,
) -> Result<(Jlink, u32), String> {
    let target = live_target(device, interface, live_attach.as_ref());
    open_tuned(probe, speed_khz, target, interface, live_attach)
}

fn open_tuned(
    probe: Option<u32>,
    speed_khz: u32,
    device: &str,
    interface: DebugInterface,
    live_attach: Option<LiveAttach>,
) -> Result<(Jlink, u32), String> {
    let (speed, jlink) = descend(&speed_ladder(speed_khz), |speed| {
        Jlink::open_device_with_attach(probe, speed, device, interface, live_attach.clone())
    })?;
    Ok((jlink, speed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h745_live_swd_preserves_explicit_attach_scripts_and_other_targets() {
        let device = "STM32H745II";
        let attach = LiveAttach {
            core: "Cortex-M7".into(),
            script: "InitTarget".into(),
        };
        assert_eq!(live_target(device, DebugInterface::Swd, None), "Cortex-M7");
        assert_eq!(live_target(device, DebugInterface::Jtag, None), device);
        assert_eq!(
            live_target(device, DebugInterface::Swd, Some(&attach)),
            device
        );
        assert_eq!(
            live_target("STM32G474RE", DebugInterface::Swd, None),
            "STM32G474RE"
        );
    }

    #[test]
    fn ladders_halve_down_to_floor() {
        assert_eq!(speed_ladder(4000), vec![4000, 2000, 1000, 500, 250, 125]);
        assert_eq!(speed_ladder(50), vec![50]);
        assert_eq!(
            rate_ladder(2000),
            vec![2000, 1000, 500, 250, 125, 62, 31, 15, 10]
        );
        assert_eq!(rate_ladder(10), vec![10]);
    }

    #[test]
    fn descend_stops_at_first_success() {
        let mut calls = Vec::new();
        let result = descend(&[4000, 2000, 1000], |value| {
            calls.push(value);
            if value <= 2000 {
                Ok(value / 10)
            } else {
                Err("rate too high".into())
            }
        });
        assert_eq!(result, Ok((2000, 200)));
        assert_eq!(calls, vec![4000, 2000]);
    }
}
