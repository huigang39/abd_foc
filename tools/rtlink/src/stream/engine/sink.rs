use super::*;

pub(super) struct TimelineSink {
    headers: Vec<String>,
    csv: Option<BufWriter<std::fs::File>>,
    udp: Option<(UdpSocket, String)>,
    pub(super) gui: Option<crate::gui_bridge::GuiStreamClient>,
    hold_values: bool,
    held: Vec<f64>,
    row_scratch: Vec<f64>,
    pending_rows: usize,
    last_flush: Instant,
    pub(super) emitted_rows: u64,
}

impl TimelineSink {
    pub(super) fn create(
        headers: Vec<String>,
        csv_path: Option<&Path>,
        hold_values: bool,
        udp_target: Option<&str>,
        gui_cfg: Option<&crate::gui_bridge::GuiStreamConfig>,
        profile: Option<&DeviceProfile>,
    ) -> Result<Self, String> {
        let csv = if let Some(p) = csv_path {
            if let Some(parent) = p.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(p)
                .map_err(|e| format!("无法创建 CSV 文件 {}: {e}", p.display()))?;
            let mut bw = BufWriter::new(file);
            write!(bw, "time_s").map_err(|e| e.to_string())?;
            for h in &headers {
                let safe = h.replace([',', '\r', '\n'], "_");
                write!(bw, ",{safe}").map_err(|e| e.to_string())?;
            }
            writeln!(bw).map_err(|e| e.to_string())?;
            bw.flush().map_err(|e| e.to_string())?;
            Some(bw)
        } else {
            None
        };
        let udp = if let Some(dest) = udp_target {
            let sock = UdpSocket::bind("0.0.0.0:0")
                .map_err(|e| format!("无法绑定本地 UDP 发送套接字: {e}"))?;
            let _ = sock.set_nonblocking(true);
            Some((sock, dest.to_owned()))
        } else {
            None
        };
        let gui = match gui_cfg {
            Some(g) => Some(crate::gui_bridge::open_stream(
                g, &headers, profile,
            )?),
            None => None,
        };
        let n = headers.len();
        Ok(Self {
            headers,
            csv,
            udp,
            gui,
            hold_values,
            held: vec![f64::NAN; n],
            row_scratch: vec![f64::NAN; n],
            pending_rows: 0,
            last_flush: Instant::now(),
            emitted_rows: 0,
        })
    }

    pub(super) fn emit(&mut self, t_s: f64, updates: &[(usize, f64)]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        self.emitted_rows += 1;
        if self.hold_values {
            for &(col, val) in updates {
                if col < self.held.len() && val.is_finite() {
                    self.held[col] = val;
                }
            }
        }
        if let Some(bw) = &mut self.csv {
            if self.hold_values {
                self.row_scratch.copy_from_slice(&self.held);
            } else {
                self.row_scratch.fill(f64::NAN);
                for &(col, val) in updates {
                    if col < self.row_scratch.len() {
                        self.row_scratch[col] = val;
                    }
                }
            }
            write!(bw, "{t_s:.6}").map_err(|e| e.to_string())?;
            for &v in &self.row_scratch {
                if v.is_finite() {
                    write!(bw, ",{v:.6}").map_err(|e| e.to_string())?;
                } else {
                    write!(bw, ",").map_err(|e| e.to_string())?;
                }
            }
            writeln!(bw).map_err(|e| e.to_string())?;
            self.pending_rows += 1;
            if self.pending_rows >= 64 || self.last_flush.elapsed() >= Duration::from_millis(40) {
                bw.flush().map_err(|e| e.to_string())?;
                self.pending_rows = 0;
                self.last_flush = Instant::now();
            }
        }
        if let Some((sock, dest)) = &self.udp {
            let mut obj = serde_json::Map::with_capacity(updates.len() + 1);
            obj.insert("t".into(), json!((t_s * 1e6).round() * 1e-6));
            if self.hold_values {
                for (col, &v) in self.held.iter().enumerate() {
                    if v.is_finite() {
                        obj.insert(self.headers[col].clone(), json!(v));
                    }
                }
            } else {
                for &(col, v) in updates {
                    if col < self.headers.len() && v.is_finite() {
                        obj.insert(self.headers[col].clone(), json!(v));
                    }
                }
            }
            if let Ok(line) = serde_json::to_string(&Value::Object(obj)) {
                let _ = sock.send_to(format!("{line}\n").as_bytes(), dest.as_str());
            }
        }
        if let Some(gui) = &mut self.gui {
            if self.hold_values {
                gui.push_row(t_s, &self.held);
            } else {
                self.row_scratch.fill(f64::NAN);
                for &(col, val) in updates {
                    if col < self.row_scratch.len() {
                        self.row_scratch[col] = val;
                    }
                }
                gui.push_row(t_s, &self.row_scratch);
            }
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<(), String> {
        if let Some(bw) = &mut self.csv {
            bw.flush().map_err(|e| e.to_string())?;
        }
        if let Some(gui) = &mut self.gui {
            gui.close();
        }
        Ok(())
    }
}
