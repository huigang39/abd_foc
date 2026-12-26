use super::{AudioInputDevice, AudioSourceKind, MicShared, is_virtual_cable_name};
use rt_shared::sound::{LiveVoiceProcessor, SOUND_PCM_SAMPLE_RATE_HZ};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::{self, JoinHandle};

const VIRTUAL_SINK_NAME: &str = "rtlink_motor_speaker";
const BLOCK_SAMPLES: usize = 320;

pub(super) fn list_devices() -> Vec<AudioInputDevice> {
    let Ok(output) = Command::new("pactl")
        .args(["list", "short", "sources"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cols = line.split('\t');
        let _idx = cols.next();
        let Some(name) = cols.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let is_monitor = name.ends_with(".monitor");
        let is_virtual = is_virtual_cable_name(name) || is_monitor;
        let label = if name == format!("{VIRTUAL_SINK_NAME}.monitor") {
            "ABD-FOC 电机扬声器".to_owned()
        } else if is_monitor {
            format!("系统输出监听 · {}", name.trim_end_matches(".monitor"))
        } else {
            name.to_owned()
        };
        out.push(AudioInputDevice {
            id: name.to_owned(),
            label,
            is_virtual,
        });
    }
    out
}

fn create_virtual_speaker_sink() -> Result<(String, String), String> {
    let out = Command::new("pactl")
        .args([
            "load-module",
            "module-null-sink",
            &format!("sink_name={VIRTUAL_SINK_NAME}"),
            "sink_properties=device.description=ABD-FOC_Motor_Speaker",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            format!("无法调用 pactl 创建虚拟扬声器 (请确认已安装 PipeWire/PulseAudio): {e}")
        })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(format!("创建 Linux 虚拟扬声器失败: {err}"));
    }
    let module_id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if module_id.is_empty() {
        return Err("pactl 未返回虚拟扬声器模块编号".into());
    }
    Ok((module_id, format!("{VIRTUAL_SINK_NAME}.monitor")))
}

fn resolve_default_monitor() -> String {
    if let Ok(out) = Command::new("pactl")
        .arg("get-default-sink")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        && out.status.success()
    {
        let sink = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !sink.is_empty() {
            return format!("{sink}.monitor");
        }
    }
    "@DEFAULT_MONITOR@".to_owned()
}

fn spawn_capture_process(target: Option<&str>, allow_arecord: bool) -> Result<Child, String> {
    if let Some(dev) = target.filter(|s| !s.is_empty())
        && (dev.starts_with('-') || dev.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r'))
    {
        return Err("无效的音频输入设备标识".into());
    }
    let rate = SOUND_PCM_SAMPLE_RATE_HZ.to_string();

    let mut parec_args = vec![
        "--format=s16le".to_owned(),
        format!("--rate={rate}"),
        "--channels=1".to_owned(),
        "--latency-msec=20".to_owned(),
    ];
    if let Some(dev) = target.filter(|s| !s.is_empty()) {
        parec_args.push(format!("--device={dev}"));
    }
    if let Ok(child) = Command::new("parec")
        .args(&parec_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        return Ok(child);
    }

    let mut pw_args = vec![
        "--record".to_owned(),
        "--raw".to_owned(),
        "--format".to_owned(),
        "s16".to_owned(),
        "--rate".to_owned(),
        rate.clone(),
        "--channels".to_owned(),
        "1".to_owned(),
    ];
    if let Some(dev) = target.filter(|s| !s.is_empty()) {
        pw_args.push("--target".to_owned());
        pw_args.push(dev.to_owned());
    }
    pw_args.push("-".to_owned());
    if let Ok(child) = Command::new("pw-cat")
        .args(&pw_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        return Ok(child);
    }

    if allow_arecord
        && let Ok(child) = Command::new("arecord")
            .args(["-q", "-f", "S16_LE", "-r", &rate, "-c", "1", "-t", "raw"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    {
        return Ok(child);
    }

    Err(
        "未找到可用的 Linux 音频采集工具 (请安装 pulseaudio-utils / pipewire-bin / alsa-utils)"
            .into(),
    )
}

pub(super) struct PlatformCapture {
    stopping: Arc<AtomicBool>,
    child: Arc<std::sync::Mutex<Option<Child>>>,
    virtual_module_id: Option<String>,
    worker: Option<JoinHandle<()>>,
}

impl PlatformCapture {
    pub(super) fn start(
        source: AudioSourceKind,
        device_id: &str,
        shared: Arc<MicShared>,
    ) -> Result<(Self, String), String> {
        let mut virtual_module_id = None;
        let (target, active_label, allow_arecord) = match source {
            AudioSourceKind::VirtualSpeaker => {
                let (mod_id, monitor_src) = create_virtual_speaker_sink()?;
                virtual_module_id = Some(mod_id);
                (
                    Some(monitor_src),
                    "ABD-FOC Motor Speaker (虚拟扬声器)".to_owned(),
                    false,
                )
            }
            AudioSourceKind::Loopback => {
                let monitor = if !device_id.trim().is_empty() {
                    device_id.to_owned()
                } else {
                    resolve_default_monitor()
                };
                (
                    Some(monitor),
                    "系统声音 (PipeWire/Pulse 环回)".to_owned(),
                    false,
                )
            }
            AudioSourceKind::Mic => {
                let target = (!device_id.trim().is_empty()).then(|| device_id.to_owned());
                let label = target.clone().unwrap_or_else(|| "默认麦克风".to_owned());
                (target, label, true)
            }
        };

        let mut child = match spawn_capture_process(target.as_deref(), allow_arecord) {
            Ok(c) => c,
            Err(e) => {
                if let Some(mod_id) = virtual_module_id {
                    let _ = Command::new("pactl")
                        .args(["unload-module", &mod_id])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                return Err(e);
            }
        };

        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(mod_id) = virtual_module_id {
                let _ = Command::new("pactl")
                    .args(["unload-module", &mod_id])
                    .status();
            }
            return Err("无法读取 Linux 音频采集流".into());
        };

        let stopping = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stopping);
        let child_slot = Arc::new(std::sync::Mutex::new(Some(child)));
        let worker_child = Arc::clone(&child_slot);
        let worker = thread::spawn(move || {
            let mut dsp = LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ);
            let mut acoustic_seen = 0u64;
            let mut raw = vec![0u8; BLOCK_SAMPLES * 2 + 1];
            let mut carry = 0usize;
            let mut mono = Vec::with_capacity(BLOCK_SAMPLES);
            let mut ulaw = Vec::with_capacity(BLOCK_SAMPLES);

            while !stop_flag.load(Ordering::Acquire) {
                match stdout.read(&mut raw[carry..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let total = carry + n;
                        let samples = total / 2;
                        let used = samples * 2;
                        if samples == 0 {
                            carry = total;
                            continue;
                        }
                        mono.clear();
                        for pair in raw[..used].chunks_exact(2) {
                            let s = i16::from_le_bytes([pair[0], pair[1]]);
                            mono.push(f32::from(s) * (1.0 / 32768.0));
                        }
                        if total > used {
                            raw[0] = raw[used];
                            carry = 1;
                        } else {
                            carry = 0;
                        }
                        shared.push_raw_pcm(&mono);
                        ulaw.clear();
                        dsp.set_tone(shared.tone());
                        shared.sync_acoustic_comp(&mut dsp, &mut acoustic_seen);
                        let lvl = dsp.process_f32(
                            &mono,
                            SOUND_PCM_SAMPLE_RATE_HZ,
                            shared.gain(),
                            shared.noise_gate(),
                            shared.music_mode(),
                            &mut ulaw,
                        );
                        shared.push_processed(&ulaw, lvl);
                    }
                }
            }
            if let Ok(mut guard) = worker_child.lock()
                && let Some(mut proc) = guard.take()
            {
                let _ = proc.kill();
                let _ = proc.wait();
            }
        });

        Ok((
            Self {
                stopping,
                child: child_slot,
                virtual_module_id,
                worker: Some(worker),
            },
            active_label,
        ))
    }
}

impl Drop for PlatformCapture {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut proc) = guard.take()
        {
            let _ = proc.kill();
            let _ = proc.wait();
        }
        if let Some(mod_id) = self.virtual_module_id.take() {
            let _ = Command::new("pactl")
                .args(["unload-module", &mod_id])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
