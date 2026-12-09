use std::collections::BTreeMap;

pub struct BuildProgress {
    pub stages: BTreeMap<String, (usize, usize)>,
    pub label: String,
    pub active: String,
    pub title: &'static str,
    allowed_stages: &'static [&'static str],
}

impl BuildProgress {
    pub fn for_generate() -> Self {
        Self {
            stages: Default::default(),
            label: "准备生成源码".into(),
            active: String::new(),
            title: abd_core::tr!("build.generate_firmware"),
            allowed_stages: &["源码", "封存"],
        }
    }

    pub fn for_compile() -> Self {
        Self {
            stages: Default::default(),
            label: "准备编译固件".into(),
            active: String::new(),
            title: abd_core::tr!("build.compile_firmware"),
            allowed_stages: &["源码", "cm7", "cm4", "rv32", "cm33", "封存"],
        }
    }

    pub fn for_flash() -> Self {
        Self {
            stages: Default::default(),
            label: "准备固件".into(),
            active: String::new(),
            title: "烧录固件",
            allowed_stages: &[
                "准备",
                "连接",
                "下载",
                "比较",
                "擦除",
                "写入",
                "校验",
                "读回校验",
                "复位",
                "完成",
            ],
        }
    }

    pub fn feed(&mut self, message: &str) {
        let Some(first_line) = message.lines().map(str::trim).find(|line| !line.is_empty()) else {
            return;
        };
        let Some(rest) = first_line.strip_prefix('[') else {
            return;
        };
        let Some((head, detail)) = rest.split_once(']') else {
            return;
        };
        let mut tokens = head.split_whitespace();
        let (Some(stage), counter) = (tokens.next(), tokens.next()) else {
            return;
        };
        if !self.allowed_stages.contains(&stage) {
            return;
        }
        self.active = stage.to_owned();
        let clean_detail = detail.trim();
        self.label = if matches!(stage, "cm7" | "cm4" | "rv32" | "cm33") {
            format!("{}: {}", stage.to_uppercase(), clean_detail)
        } else {
            clean_detail.to_owned()
        };
        match counter {
            Some("链接") => {
                self.stages.insert(stage.to_owned(), (0, 0));
            }
            Some(counter) => {
                if let Some((done, total)) = counter.split_once('/')
                    && let (Ok(done), Ok(total)) = (done.parse::<usize>(), total.parse::<usize>())
                {
                    self.stages
                        .insert(stage.to_owned(), (done.min(total), total));
                }
            }
            None => {
                self.stages.insert(stage.to_owned(), (0, 0));
            }
        }
    }

    pub fn fraction(&self) -> Option<f32> {
        self.counter()
            .map(|(done, total)| done.min(total) as f32 / total as f32)
    }

    pub fn counter(&self) -> Option<(usize, usize)> {
        self.stages
            .get(&self.active)
            .copied()
            .filter(|(_, total)| *total > 0)
    }
}
