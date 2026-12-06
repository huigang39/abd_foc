use std::collections::BTreeMap;

pub struct BuildProgress {
    pub stages: BTreeMap<String, (usize, usize)>,
    pub label: String,
    pub active: String,
    pub title: &'static str,
    weights: &'static [(&'static str, f64)],
}

impl BuildProgress {
    pub fn for_generate() -> Self {
        Self {
            stages: Default::default(),
            label: String::new(),
            active: String::new(),
            title: rtcore::tr!("build.generate_firmware"),
            weights: &[("源码", 0.9), ("封存", 0.1)],
        }
    }

    pub fn for_compile() -> Self {
        Self {
            stages: Default::default(),
            label: String::new(),
            active: String::new(),
            title: rtcore::tr!("build.compile_firmware"),
            weights: &[
                ("源码", 0.05),
                ("cm7", 0.425),
                ("cm4", 0.425),
                ("封存", 0.10),
            ],
        }
    }

    pub fn feed(&mut self, message: &str) {
        self.label = message.chars().take(72).collect();
        let Some(rest) = message.strip_prefix('[') else {
            return;
        };
        let Some((head, _)) = rest.split_once(']') else {
            return;
        };
        let mut tokens = head.split_whitespace();
        let (Some(stage), counter) = (tokens.next(), tokens.next()) else {
            return;
        };
        if !self.weights.iter().any(|(name, _)| *name == stage) {
            return;
        }
        self.active = stage.to_owned();
        match counter {
            Some("链接") => {
                let entry = self.stages.entry(stage.to_owned()).or_insert((0, 1));
                entry.1 = entry.1.max(1);
                entry.0 = entry.1;
            }
            Some(counter) => {
                if let Some((done, total)) = counter.split_once('/')
                    && let (Ok(done), Ok(total)) = (done.parse::<usize>(), total.parse::<usize>())
                {
                    let entry = self.stages.entry(stage.to_owned()).or_insert((0, total));
                    entry.1 = entry.1.max(total);
                    entry.0 = entry.0.max(done).min(entry.1);
                }
            }
            None => {
                self.stages.insert(stage.to_owned(), (1, 1));
            }
        }
    }

    pub fn fraction(&self) -> f32 {
        self.weights
            .iter()
            .map(|&(name, weight)| {
                let ratio = self
                    .stages
                    .get(name)
                    .map(|&(done, total)| {
                        if total > 0 {
                            done.min(total) as f64 / total as f64
                        } else {
                            0.0
                        }
                    })
                    .unwrap_or(0.0);
                weight * ratio
            })
            .sum::<f64>() as f32
    }

    pub fn counter(&self) -> Option<(usize, usize)> {
        self.stages
            .get(&self.active)
            .copied()
            .filter(|(_, total)| *total > 1)
    }
}
