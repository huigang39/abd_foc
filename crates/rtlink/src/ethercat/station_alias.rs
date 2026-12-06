use super::{Slave, native};
use std::ffi::CStr;



#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StationAlias {
    pub position: u16,
    pub active: u16,
    pub stored: u16,
}

trait Eeprom {
    fn header(&mut self) -> Result<[u8; 32], String>;
    fn write(&mut self, word: u16, value: u16) -> Result<(), String>;
    fn active(&mut self) -> Result<u16, String>;
}

fn crc(header: &[u8; 32]) -> u8 {
    let mut crc = 0xffu8;
    for byte in &header[..14] {
        crc ^= byte;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 0x80 != 0 { 0x07 } else { 0 };
        }
    }
    crc
}

fn word(header: &[u8; 32], index: usize) -> u16 {
    u16::from_le_bytes([header[index * 2], header[index * 2 + 1]])
}

fn access(
    io: &mut impl Eeprom,
    expected: &Slave,
    value: Option<u16>,
) -> Result<StationAlias, String> {
    let original = io.header()?;
    if crc(&original) != original[14] {
        return Err("从站 EEPROM 校验不通过，未修改别名。".into());
    }
    let identity_matches = original[16..]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .eq([
            expected.vendor,
            expected.product,
            expected.revision,
            expected.serial,
        ]);
    let active = io.active()?;
    if !identity_matches || active != expected.alias {
        return Err("从站信息已变化，请重新扫描后设置别名。".into());
    }
    let stored = word(&original, 4);
    let Some(value) = value.filter(|value| *value != stored) else {
        return Ok(StationAlias {
            position: expected.position,
            active,
            stored,
        });
    };
    let mut updated = original;
    updated[8..10].copy_from_slice(&value.to_le_bytes());
    updated[14] = crc(&updated);
    let result = (|| {
        io.write(4, value)?;
        io.write(7, word(&updated, 7))?;
        if io.header()? != updated {
            return Err("别名回读校验失败。".to_owned());
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = io.write(4, word(&original, 4));
        let _ = io.write(7, word(&original, 7));
        let readback = io.header();
        return Err(if readback == Ok(original) {
            format!("{error} 已恢复原别名。")
        } else {
            format!("{error} 原配置恢复失败；请保持从站供电并检查连接后重试。")
        });
    }
    Ok(StationAlias {
        position: expected.position,
        active,
        stored: value,
    })
}

struct NativeEeprom(u16);
fn native_error(message: &str) -> String {
    let mut data = [0; 384];
    unsafe { native::abd_ethercat_alias_error(data.as_mut_ptr(), data.len() as i32) };
    let detail = unsafe { CStr::from_ptr(data.as_ptr()) }.to_string_lossy();
    let message = if detail.starts_with("Station address changed:") {
        "从站配置地址已变化，请停止其他 EtherCAT 主站后重新扫描。"
    } else {
        message
    };
    if detail.is_empty() {
        message.to_owned()
    } else {
        format!("{message} {detail}")
    }
}
impl Eeprom for NativeEeprom {
    fn header(&mut self) -> Result<[u8; 32], String> {
        let mut data = [0; 32];
        if unsafe { native::abd_ethercat_alias_header(self.0, data.as_mut_ptr()) } != 1 {
            return Err(native_error("读取从站 EEPROM 失败。"));
        }
        Ok(data)
    }
    fn write(&mut self, word: u16, value: u16) -> Result<(), String> {
        if unsafe { native::abd_ethercat_alias_word(self.0, word, value) } != 1 {
            return Err(native_error(&format!("写入 EEPROM 字 {word:#06x} 失败。")));
        }
        Ok(())
    }
    fn active(&mut self) -> Result<u16, String> {
        let mut value = 0;
        if unsafe { native::abd_ethercat_alias_active(self.0, &mut value) } != 1 {
            return Err(native_error("读取当前从站别名失败。"));
        }
        Ok(value)
    }
}

pub(super) fn native_access(expected: &Slave, value: Option<u16>) -> Result<StationAlias, String> {
    let mut owner = 0;
    match unsafe { native::abd_ethercat_alias_begin(expected.position, &mut owner) } {
        1 => (),
        -1 => return Err(native_error("无法访问 EEPROM，且控制权恢复失败。")),
        _ => return Err(native_error("无法访问从站 EEPROM。")),
    }
    let result = access(&mut NativeEeprom(expected.position), expected, value);
    if unsafe { native::abd_ethercat_alias_end(expected.position, owner) } != 1 {
        return Err(match result {
            Ok(_) => native_error("别名已回读，但 EEPROM 控制权恢复失败。"),
            Err(error) => native_error(&format!("{error} EEPROM 控制权恢复失败。")),
        });
    }
    result
}
