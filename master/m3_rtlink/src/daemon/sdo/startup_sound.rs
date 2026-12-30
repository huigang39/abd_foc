use super::*;
use rt_shared::sound::{
    SOUND_PCM_MAGIC, STARTUP_SOUND_EMPTY_MAGIC, STARTUP_SOUND_FLAG_ENABLED,
    STARTUP_SOUND_FLAG_HARMONICS, STARTUP_SOUND_MAGIC, STARTUP_SOUND_MAX_BYTES,
    STARTUP_SOUND_NAME_BYTES,
};

pub(super) const OP_STARTUP_SOUND: u32 = 13;
pub(super) const SUBOP_INFO: u32 = 0;
pub(super) const SUBOP_STAGE: u32 = 1;
pub(super) const SUBOP_COMMIT: u32 = 2;
pub(super) const SUBOP_SET_ENABLED: u32 = 3;
pub(super) const SUBOP_CLEAR: u32 = 4;
pub(super) const SUBOP_PREVIEW: u32 = 5;
const CHUNK_MAX: usize = 176;
const RESERVED_OFFSET: u32 = 336;

const CAP_MAGIC: u32 = 0x3143_4150;

pub(super) enum Mode {
    Info {
        silent_unsupported: bool,
    },
    Upload {
        blob: Vec<u8>,
        offset: usize,
        note_count: u16,
    },
    SetEnabled,
    Clear,
    Preview,
}

pub(super) struct Op {
    mode: Mode,
    tx: Option<Sender<Result<Value, String>>>,
}

impl Op {
    pub(super) fn is_background(&self) -> bool {
        self.tx.is_none()
    }

    pub(super) fn info(
        tx: Option<Sender<Result<Value, String>>>,
        silent_unsupported: bool,
    ) -> Self {
        Self {
            mode: Mode::Info { silent_unsupported },
            tx,
        }
    }

    pub(super) fn upload(
        blob: Vec<u8>,
        note_count: u16,
        tx: Sender<Result<Value, String>>,
    ) -> Self {
        Self {
            mode: Mode::Upload {
                blob,
                offset: 0,
                note_count,
            },
            tx: Some(tx),
        }
    }

    pub(super) fn set_enabled(tx: Sender<Result<Value, String>>) -> Self {
        Self {
            mode: Mode::SetEnabled,
            tx: Some(tx),
        }
    }

    pub(super) fn clear(tx: Sender<Result<Value, String>>) -> Self {
        Self {
            mode: Mode::Clear,
            tx: Some(tx),
        }
    }

    pub(super) fn preview(tx: Sender<Result<Value, String>>) -> Self {
        Self {
            mode: Mode::Preview,
            tx: Some(tx),
        }
    }

    pub(super) fn is_flash_write(cmd: &[u32; 9]) -> bool {
        cmd[2] == OP_STARTUP_SOUND
            && matches!(cmd[3], SUBOP_COMMIT | SUBOP_SET_ENABLED | SUBOP_CLEAR)
    }

    pub(super) fn is_mutating(cmd: &[u32; 9]) -> bool {
        cmd[2] == OP_STARTUP_SOUND
            && matches!(
                cmd[3],
                SUBOP_STAGE | SUBOP_COMMIT | SUBOP_SET_ENABLED | SUBOP_CLEAR | SUBOP_PREVIEW
            )
    }

    pub(super) fn prepare_send(
        &self,
        cmd: &mut [u32; 9],
        base: u32,
        write: &impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Mode::Upload { blob, offset, .. } = &self.mode
            && cmd[3] == SUBOP_STAGE
        {
            let end = (*offset + CHUNK_MAX).min(blob.len());
            let chunk = &blob[*offset..end];
            let mut padded = [0u8; CHUNK_MAX];
            padded[..chunk.len()].copy_from_slice(chunk);
            write(base + RESERVED_OFFSET, &padded)?;
            cmd[4] = *offset as u32;
            cmd[5] = chunk.len() as u32;
            cmd[6] = crc32_ieee(chunk);
        }
        Ok(())
    }

    pub(super) fn receive(
        &mut self,
        cmd: &mut [u32; 9],
        reply: &[u8; 256],
    ) -> Result<Option<Value>, String> {
        let status = word(reply, 1);
        match status {
            1 => {}
            2 => {
                if let Mode::Info {
                    silent_unsupported: true,
                } = self.mode
                {
                    return Ok(Some(json!({
                        "supported": false,
                        "stored": false,
                        "enabled": false
                    })));
                }
                return Err("当前设备固件不支持在线写入上电音效, 请先升级固件".into());
            }
            3 => return Err("设备拒绝了上电音效数据, 请检查曲目或参数".into()),
            4 => return Err("设备正忙或需要先失能再操作上电音效".into()),
            6 => {
                let (blob_len, note_count) = match &self.mode {
                    Mode::Upload {
                        blob, note_count, ..
                    } => (blob.len(), *note_count),
                    _ => (0, 0),
                };
                if word(reply, 20) == CAP_MAGIC {
                    let free = word(reply, 19) as usize;
                    let cause = word(reply, 21);
                    let needed = word(reply, 22) as usize;
                    let max_notes = free.saturating_sub(40) / 6;
                    return Err(match cause {
                        1 => format!(
                            "设备参数区剩余空间不足 (剩余 {free} 字节 / 最多约 {max_notes} 音符, 当前片段需 {needed} 字节 / {note_count} 音符), 请缩短选取片段"
                        ),
                        2 => "设备 Flash 参数区拒绝写入 (可能正忙或上次写入异常, 请重启设备后重试)"
                            .into(),
                        3 => "设备 Flash 擦写或校验失败, 请检查供电后重试".into(),
                        _ => format!(
                            "写入上电音效到设备 Flash 失败 (剩余 {free} 字节, 需 {needed} 字节)"
                        ),
                    });
                }
                if blob_len > 0 {
                    return Err(format!(
                        "写入设备 Flash 失败: 当前片段占 {blob_len} 字节 ({note_count} 音符), 可能超出设备参数区 4096 字节剩余空间, 请缩短选取片段后重试"
                    ));
                }
                return Err("写入上电音效到设备 Flash 失败".into());
            }
            7 => return Err("设备参数存储区为只读状态".into()),
            _ => return Err("设备会话无效, 请重新连接".into()),
        }

        if let Mode::Upload { blob, offset, .. } = &mut self.mode
            && cmd[3] == SUBOP_STAGE
        {
            let sent = cmd[5] as usize;
            *offset = (*offset + sent).min(blob.len());
            if *offset < blob.len() {
                return Ok(None);
            }
            cmd[3] = SUBOP_COMMIT;
            cmd[4] = blob.len() as u32;
            cmd[5] = crc32_ieee(blob);
            cmd[6] = 0;
            return Ok(None);
        }

        Ok(Some(decode_status(reply)?))
    }

    pub(super) fn complete(self, result: Result<Value, String>) {
        if let Some(tx) = self.tx {
            let _ = tx.send(result);
        }
    }
}

pub(super) fn decode_status(reply: &[u8; 256]) -> Result<Value, String> {
    let cap_bytes = (word(reply, 20) == CAP_MAGIC).then(|| word(reply, 19));
    let pcm_addr =
        (word(reply, 23) == SOUND_PCM_MAGIC && word(reply, 24) != 0).then(|| word(reply, 24));
    let magic = word(reply, 7);
    if magic == STARTUP_SOUND_EMPTY_MAGIC {
        let mut out = json!({
            "supported": true,
            "stored": false,
            "enabled": false,
            "name": "",
            "noteCount": 0,
            "durationMs": 0,
            "amplitudeA": 0.0
        });
        if let Some(free) = cap_bytes {
            out["freeBytes"] = json!(free);
            out["maxNotes"] = json!(free.saturating_sub(40) / 6);
        }
        if let Some(addr) = pcm_addr {
            out["pcmStreamAddr"] = json!(addr);
        }
        return Ok(out);
    }
    if magic != STARTUP_SOUND_MAGIC {
        return Err("设备返回的上电音效信息格式无效".into());
    }
    let w8 = word(reply, 8);
    let w9 = word(reply, 9);
    let w10 = word(reply, 10);
    let total_bytes = word(reply, 11);
    let crc = word(reply, 12);
    let flags = (w8 & 0xff) as u8;
    let note_count = (w8 >> 16) as u16;
    let duration_ms = (w9 & 0xffff) as u16;
    let amplitude_ma = (w9 >> 16) as u16;
    let attack_ms = (w10 & 0xff) as u8;
    let decay_ms = ((w10 >> 8) & 0xff) as u8;
    let release_ms = ((w10 >> 16) & 0xff) as u8;
    let sustain_u8 = ((w10 >> 24) & 0xff) as u8;
    let name_bytes = &reply[52..52 + STARTUP_SOUND_NAME_BYTES];
    let name = text_field(name_bytes);
    let mut out = json!({
        "supported": true,
        "stored": true,
        "enabled": (flags & STARTUP_SOUND_FLAG_ENABLED) != 0,
        "harmonics": (flags & STARTUP_SOUND_FLAG_HARMONICS) != 0,
        "name": name,
        "noteCount": note_count,
        "durationMs": duration_ms,
        "amplitudeA": (f64::from(amplitude_ma) / 1000.0 * 1000.0).round() / 1000.0,
        "attackMs": attack_ms,
        "decayMs": decay_ms,
        "releaseMs": release_ms,
        "sustain": (f64::from(sustain_u8) / 255.0 * 100.0).round() / 100.0,
        "totalBytes": total_bytes,
        "crc32": format!("0x{crc:08X}")
    });
    if let Some(free) = cap_bytes {
        out["freeBytes"] = json!(free);
        out["maxNotes"] = json!(free.saturating_sub(40) / 6);
    }
    if let Some(addr) = pcm_addr {
        out["pcmStreamAddr"] = json!(addr);
    }
    Ok(out)
}

pub(super) type StartupSoundReply = (Receiver<Result<Value, String>>, i64, Option<String>);

pub(super) fn begin(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<StartupSoundReply, String> {
    if !state.connected {
        return Err("请先连接设备".into());
    }
    if !state.has_seqlock_mailbox() || address(&state.profile).is_none() {
        return Err("当前连接方式暂不支持在线写入上电音效, 请通过 J-Link 参数邮箱连接".into());
    }
    let device = state.device_session.as_ref().ok_or("请先连接设备")?.id;
    if state.fault_reset.is_some() || state.sdo.running() || state.sdo.calibration_refresh.is_some()
    {
        return Err(SDO_BUSY.into());
    }
    let boot = state.sdo.boot;
    if boot == 0 {
        return Err("正在等待设备参数初始化, 请稍后重试".into());
    }
    let needs_disabled = match method {
        "sound.startup_info" => false,
        "sound.startup_preview" => params["start"].as_bool().unwrap_or(true),
        _ => true,
    };
    if needs_disabled && state.disable_available() {
        return Err("请先失能后再操作上电音效".into());
    }

    let (tx, rx) = mpsc::channel();
    let mut cmd = [0u32; 9];
    cmd[2] = OP_STARTUP_SOUND;
    cmd[8] = boot;

    let (op, log_msg) = match method {
        "sound.startup_info" => {
            cmd[3] = SUBOP_INFO;
            (Op::info(Some(tx), false), None)
        }
        "sound.startup_save" => {
            if state.midi.playing {
                state.midi.stop();
            }
            let max_blob_bytes = state
                .sdo
                .startup_sound
                .get("freeBytes")
                .and_then(Value::as_u64)
                .map(|v| (v as usize).min(STARTUP_SOUND_MAX_BYTES));
            let opts = rt_shared::sound::StartupChimeOptions {
                enabled: params["enabled"].as_bool().unwrap_or(true),
                start_s: params.get("startS").and_then(as_f64).unwrap_or(0.0),
                max_duration_s: params.get("maxDurationS").and_then(as_f64).unwrap_or(5.0),
                max_blob_bytes,
            };
            let limit_a = state.midi_current_limit_a();
            let (blob, summary) = state.midi.encode_startup_chime(opts, limit_a)?;
            if blob.len() > STARTUP_SOUND_MAX_BYTES {
                return Err("上电音效数据超出 Flash 限制".into());
            }
            cmd[3] = SUBOP_STAGE;
            let trunc = if summary.truncated {
                " (已截取前段)"
            } else {
                ""
            };
            let msg = format!(
                "已写入设备上电音效: {} ({:.2}s · {} 音符 · {:.2} A){trunc}",
                summary.name,
                f64::from(summary.duration_ms) / 1000.0,
                summary.note_count,
                f64::from(summary.amplitude_ma) / 1000.0,
            );
            (Op::upload(blob, summary.note_count, tx), Some(msg))
        }
        "sound.startup_toggle" => {
            let enabled = params["enabled"].as_bool().ok_or("缺少 enabled 参数")?;
            cmd[3] = SUBOP_SET_ENABLED;
            cmd[4] = u32::from(enabled);
            let msg = if enabled {
                "已开启设备上电音效".to_owned()
            } else {
                "已关闭设备上电音效 (曲目仍保留在 Flash 中)".to_owned()
            };
            (Op::set_enabled(tx), Some(msg))
        }
        "sound.startup_clear" => {
            cmd[3] = SUBOP_CLEAR;
            (Op::clear(tx), Some("已清除设备上电音效".to_owned()))
        }
        "sound.startup_preview" => {
            let start = params["start"].as_bool().unwrap_or(true);
            cmd[3] = SUBOP_PREVIEW;
            cmd[4] = u32::from(start);
            let msg = if start {
                "开始试播设备 Flash 中的上电音效".to_owned()
            } else {
                "已停止试播上电音效".to_owned()
            };
            (Op::preview(tx), Some(msg))
        }
        _ => return Err(format!("未知上电音效操作: {method}")),
    };

    state.sdo.start_job(cmd, Completion::StartupSound(op));
    Ok((rx, device, log_msg))
}
