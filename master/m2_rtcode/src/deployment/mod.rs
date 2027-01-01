pub mod bootloader;
mod layout;
pub use layout::*;
pub(crate) mod calibration_faults;
pub(crate) mod fault_codes;
pub(crate) mod fault_limits;
pub mod policy;

pub use policy::{communication, execution, fault_timing, firmware_policy};

pub(crate) mod external {
    use super::{
        BootMode, inspect, primary_bank_sector_choices, primary_entry_address,
        set_primary_entry_choice,
    };
    use crate::generator::{flash, hpm_board};
    use serde_json::Value;

    fn offset(project: &Value) -> u64 {
        if hpm_board::is_target(project) {
            hpm_board::APP_ENTRY_OFFSET
        } else {
            0
        }
    }

    pub(crate) fn boot_vector(project: &Value) -> Option<u64> {
        if primary_entry_address(project)? == 0x0802_0000
            && crate::neo_pins::supported(project)
            && project["memory"]["placementMode"] == "layers"
        {
            let deployment = inspect(project);
            if deployment.boot == BootMode::External && deployment.is_core_external("cm4") {
                return Some(0x0808_0000);
            }
        }
        None
    }

    pub(crate) fn jump_address(project: &Value) -> Option<u64> {
        boot_vector(project)
            .or_else(|| primary_entry_address(project)?.checked_add(offset(project)))
    }

    fn parse_address(input: &Value) -> Result<u64, String> {
        let invalid = "请输入 32 位十六进制跳转地址";
        if let Some(number) = input.as_u64() {
            return (number <= u32::MAX as u64)
                .then_some(number)
                .ok_or_else(|| invalid.to_owned());
        }
        let text = input.as_str().ok_or(invalid)?;
        let cleaned = rt_shared::strip_number_separators(text);
        let digits = cleaned
            .strip_prefix("0x")
            .or_else(|| cleaned.strip_prefix("0X"))
            .unwrap_or(&cleaned);
        if !(1..=8).contains(&digits.len()) || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid.into());
        }
        u64::from_str_radix(digits, 16).map_err(|_| invalid.to_owned())
    }

    pub(crate) fn set_jump_address(project: &mut Value, input: &Value) -> Result<(), String> {
        let deployment = inspect(project);
        if deployment.boot != BootMode::External {
            return Err("只有\"外部保留\"模式可以设置跳转地址".into());
        }
        let address = parse_address(input)?;
        if jump_address(project) == Some(address) {
            return Ok(());
        }
        let base = address
            .checked_sub(offset(project))
            .ok_or("跳转地址低于镜像头长度")?;
        let choices = primary_bank_sector_choices(project);
        let choice = choices
            .iter()
            .skip(1)
            .find(|(_, _, start)| *start == base)
            .ok_or_else(|| format!("镜像基址 0x{base:08X} 必须位于引导首扇区之后的可用扇区起点"))?;
        let mut next = project.clone();
        if primary_entry_address(project) != Some(base) {
            set_primary_entry_choice(&mut next, &choice.0)?;
        }
        let layout = flash::resolve(&next)?;
        let core = deployment.primary_core().ok_or("缺少主核配置")?;
        if layout[&core.id]["address"].as_u64() != Some(base)
            || jump_address(&next) != Some(address)
        {
            return Err("当前平台无法将应用链接到指定跳转地址".into());
        }
        *project = next;
        Ok(())
    }
}
