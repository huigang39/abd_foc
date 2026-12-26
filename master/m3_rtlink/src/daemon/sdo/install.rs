use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Readback {
    Normal,
    Single { slot: usize, sdo_id: u32 },
    Header,
    Project,
    SavedProject,
}

impl Readback {
    pub(super) fn installing(self) -> bool {
        matches!(self, Self::Header | Self::Project | Self::SavedProject)
    }
}

impl Job {
    pub(super) fn check_storage(&self, reply: &[u8], count: usize, rev: u32) -> Result<(), String> {
        if self.readback.installing() && (count == 0 || word(reply, 6) & 3 != 1) {
            return Err("设备没有可写的参数区或参数表为空".into());
        }
        if (self.command[2] == SAVE || self.readback == Readback::SavedProject)
            && (word(reply, 4) != rev
                || (self.readback == Readback::SavedProject
                    && (self.command[7] != rev || word(reply, 6) & 4 != 0)))
        {
            return Err("设备未确认当前版本参数已保存".into());
        }
        Ok(())
    }

    pub(super) fn check_value(&self, reply: &[u8], item: &Value) -> Result<(), String> {
        if self.readback.installing()
            && item["writable"] == true
            && (word(reply, 11) != word(reply, 13)
                || (self.readback == Readback::SavedProject && word(reply, 12) != word(reply, 13)))
        {
            return Err(format!(
                "参数 {} 与工程值不一致",
                item["index"].as_str().unwrap_or_default()
            ));
        }
        Ok(())
    }

    pub(super) fn finish_stage(&mut self) -> Result<bool, String> {
        let (stage, op) = match self.readback {
            Readback::Normal | Readback::Single { .. } => return Ok(true),
            Readback::Header => (Readback::Project, DEFAULTS),
            Readback::Project => {
                if !self.staged.iter().any(|item| item["writable"] == true) {
                    return Err("固件未提供可写工程参数".into());
                }
                self.expected = std::mem::take(&mut self.staged);
                mark_saved(&mut self.expected);
                (Readback::SavedProject, SAVE)
            }
            Readback::SavedProject => {
                if !self
                    .staged
                    .iter()
                    .filter(|v| v["writable"] == true)
                    .eq(self.expected.iter().filter(|v| v["writable"] == true))
                {
                    return Err("写入前后的参数表不一致".into());
                }
                return Ok(true);
            }
        };
        self.readback = stage;
        self.seen_ids.clear();
        self.command[2] = op;
        self.command[3..7].fill(0);
        self.sent = None;
        Ok(false)
    }
}

pub(in crate::daemon) fn install_project(
    base: u32,
    owner: u32,
    boot: u32,
    read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
    write: impl Fn(u32, &[u8]) -> Result<(), String>,
    mut heartbeat: impl FnMut() -> Result<(), String>,
    progress: &dyn Fn(&crate::jlink::flash::FlashProgressEvent),
) -> Result<(), String> {
    use crate::jlink::flash::{FlashProgressEvent, FlashProgressStage};
    let mut client = Client::default();
    let mut command = [0; 9];
    command[2] = INFO;
    command[8] = boot;
    let done = client.enqueue(command);
    if let Some(job) = client.job.as_mut() {
        job.readback = Readback::Header;
    }
    let mut previous = Readback::Normal;
    loop {
        heartbeat()?;
        if let Some(job) = &client.job
            && previous != job.readback
        {
            previous = job.readback;
            let (step, detail) = match previous {
                Readback::Header => (1, "检查参数区和设备版本"),
                Readback::Project => (2, "应用并核对当前工程参数"),
                Readback::SavedProject => (3, "写入参数区并回读校验"),
                Readback::Normal | Readback::Single { .. } => unreachable!(),
            };
            progress(&FlashProgressEvent::new(
                FlashProgressStage::Parameters,
                Some((step, 4)),
                detail,
            ));
        }
        client.tick(base, owner, &read, &write);
        match done.try_recv() {
            Ok(result) => return result,
            Err(mpsc::TryRecvError::Empty) => thread::sleep(Duration::from_millis(1)),
            Err(mpsc::TryRecvError::Disconnected) => return Err("工程参数写入中断".into()),
        }
    }
}
