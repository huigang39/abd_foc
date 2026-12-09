pub(super) struct FlashProgress {
    segments: Vec<usize>,
    verified: usize,
    verifying: bool,
    downloading: bool,
    last: String,
}

impl FlashProgress {
    pub(super) fn new(segments: Vec<usize>) -> Self {
        Self {
            segments,
            verified: 0,
            verifying: false,
            downloading: false,
            last: String::new(),
        }
    }

    pub(super) fn feed(&mut self, line: &str, report: &dyn Fn(&str)) {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        let message = if lower.starts_with("j-link>loadfile ") {
            self.downloading = true;
            Some("[下载] 写入与校验固件".to_owned())
        } else if !self.downloading {
            None
        } else if lower.starts_with("j-link>verifybin ") {
            self.verifying = true;
            Some(self.verification())
        } else if lower == "verify successful." && self.verifying {
            self.verifying = false;
            self.verified = (self.verified + 1).min(self.segments.len());
            Some(self.verification())
        } else if lower == "j-link>r" && self.verified == self.segments.len() {
            Some("[复位 0/1] 复位设备".to_owned())
        } else if lower == "j-link>g" && self.verified == self.segments.len() {
            Some("[复位 1/1] 启动设备".to_owned())
        } else {
            [
                ("comparing flash", "比较", "比较固件"),
                ("erasing flash", "擦除", "擦除 Flash"),
                ("programming flash", "写入", "写入固件"),
                ("verifying flash", "校验", "校验 Flash"),
            ]
            .into_iter()
            .find_map(|(prefix, stage, label)| {
                if !lower.starts_with(prefix) {
                    return None;
                }
                let end = lower.rfind('%')?;
                let digits = lower[..end].rsplit(|c: char| !c.is_ascii_digit()).next()?;
                let percent = digits.parse::<u8>().ok().filter(|value| *value <= 100)?;
                Some(format!("[{stage} {percent}/100] {label}"))
            })
        };
        if let Some(message) = message
            && self.last != message
        {
            report(&message);
            self.last = message;
        }
    }

    fn verification(&self) -> String {
        let done: usize = self.segments[..self.verified].iter().sum();
        let total: usize = self.segments.iter().sum();
        format!(
            "[读回校验 {done}/{total}] 读回校验 ({}/{} 段)",
            self.verified,
            self.segments.len()
        )
    }
}
