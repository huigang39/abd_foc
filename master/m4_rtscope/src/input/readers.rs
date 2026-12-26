use super::HubState;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    net::UdpSocket,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Sources {
    pub tail: Option<PathBuf>,
    pub udp: Option<u16>,
    pub stdin: bool,
    pub demo: bool,
}

pub(crate) struct Readers {
    running: Arc<AtomicBool>,
    pub names: Vec<String>,
}

impl Drop for Readers {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Sources {
    pub fn start(&self, hub: &Arc<Mutex<HubState>>) -> Result<Readers, String> {
        let running = Arc::new(AtomicBool::new(true));
        let mut sources = Vec::new();
        if let Some(udp_port) = self.udp {
            spawn_udp_reader(udp_port, Arc::clone(hub), Arc::clone(&running))?;
            sources.push(format!("udp:0.0.0.0:{udp_port}"));
        }
        if let Some(path) = self.tail.clone() {
            sources.push(format!("tail:{}", path.display()));
            spawn_tail_reader(path, Arc::clone(hub), Arc::clone(&running));
        }
        if self.stdin {
            sources.push("stdin".into());
            spawn_stdin_reader(Arc::clone(hub), Arc::clone(&running));
        }
        if self.demo {
            sources.push("demo (200 Hz)".into());
            spawn_demo_generator(Arc::clone(hub), Arc::clone(&running));
        }
        if sources.is_empty() {
            sources.push("idle".into());
        }

        Ok(Readers {
            running,
            names: sources,
        })
    }
}

fn spawn_tail_reader(path: PathBuf, hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut offset: u64 = 0;
        let mut partial: Vec<u8> = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        while running.load(Ordering::Relaxed) {
            if let Ok(mut file) = File::open(&path)
                && let Ok(meta) = file.metadata()
            {
                let len = meta.len();
                if len < offset {
                    offset = 0;
                    partial.clear();
                    if let Ok(mut guard) = hub.lock() {
                        guard.reset_file();
                    }
                }
                if len > offset && file.seek(SeekFrom::Start(offset)).is_ok() {
                    while let Ok(n) = file.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        offset += n as u64;
                        partial.extend_from_slice(&buf[..n]);
                        let mut consumed = 0;
                        if let Ok(mut guard) = hub.lock() {
                            while let Some(rel) =
                                partial[consumed..].iter().position(|&b| b == b'\n')
                            {
                                let slice = &partial[consumed..consumed + rel];
                                let line = String::from_utf8_lossy(slice);
                                guard.ingest_line(line.trim_end_matches('\r'));
                                consumed += rel + 1;
                            }
                        }
                        if consumed > 0 {
                            partial.drain(..consumed);
                        } else if partial.len() > 4 * 1024 * 1024 {
                            partial.clear();
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
}

fn spawn_udp_reader(
    port: u16,
    hub: Arc<Mutex<HubState>>,
    running: Arc<AtomicBool>,
) -> Result<(), String> {
    let socket = UdpSocket::bind(("0.0.0.0", port)).map_err(|error| {
        crate::tr_format!(
            "Failed to bind UDP port {port}: {error}",
            "无法绑定 UDP 端口 {port}: {error}"
        )
    })?;
    let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));
    thread::spawn(move || {
        let mut buf = [0u8; 65535];
        while running.load(Ordering::Relaxed) {
            if let Ok((len, _)) = socket.recv_from(&mut buf)
                && let Ok(text) = std::str::from_utf8(&buf[..len])
                && let Ok(mut guard) = hub.lock()
            {
                for line in text.lines() {
                    guard.ingest_line(line);
                }
            }
        }
    });
    Ok(())
}

fn spawn_stdin_reader(hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    thread::spawn(move || {
        let stdin = std::io::stdin();
        let reader = BufReader::new(stdin.lock());
        for line in reader.lines() {
            if !running.load(Ordering::Relaxed) {
                break;
            }
            let Ok(text) = line else {
                break;
            };
            if let Ok(mut guard) = hub.lock() {
                guard.ingest_line(&text);
            }
        }
    });
}

fn spawn_demo_generator(hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    {
        use std::f64::consts::TAU;
        let shift = TAU / 3.0;
        if let Ok(mut guard) = hub.lock() {
            guard.push_sample(
                0.0,
                &[
                    ("phase_a".into(), 0.0),
                    ("phase_b".into(), (-shift).sin()),
                    ("phase_c".into(), shift.sin()),
                ],
            );
        }
    }
    thread::spawn(move || {
        use std::f64::consts::TAU;
        let start = Instant::now();
        let mut prev_t = 0.0_f64;
        let mut theta = 0.0_f64;
        let shift = TAU / 3.0;
        while running.load(Ordering::Relaxed) {
            let t = start.elapsed().as_secs_f64();
            let dt = (t - prev_t).clamp(0.0, 0.05);
            prev_t = t;
            let freq_hz = 1.6 + 0.85 * (t * 0.52).sin();
            let amp = 1.0 + 0.32 * (t * 0.37).sin();
            theta = (theta + TAU * freq_hz * dt) % TAU;
            let phase_a = amp * theta.sin();
            let phase_b = amp * (theta - shift).sin();
            let phase_c = amp * (theta + shift).sin();
            if let Ok(mut guard) = hub.lock() {
                guard.push_sample(
                    t,
                    &[
                        ("phase_a".into(), phase_a),
                        ("phase_b".into(), phase_b),
                        ("phase_c".into(), phase_c),
                    ],
                );
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
}
