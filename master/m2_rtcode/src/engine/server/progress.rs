use super::*;

pub(super) struct Reporter<'a, W> {
    writer: Option<&'a mut W>,
    id: &'a Value,
    compile: bool,
    start: u32,
    span: u32,
    percent: u32,
}

fn fraction(s: &str) -> Option<(u32, u32)> {
    let (done, total) = s.split_once('/')?;
    let (done, total) = (done.parse().ok()?, total.parse().ok()?);
    (total > 0 && total <= 1_000_000 && done <= total).then_some((done, total))
}

impl<'a, W: Write> Reporter<'a, W> {
    pub fn new(req: &'a Value, writer: &'a mut W) -> Self {
        Self {
            writer: Some(writer),
            id: &req["id"],
            compile: req["method"] == "project.build",
            start: 15,
            span: 74,
            percent: 0,
        }
    }

    fn step(&mut self, line: &str) -> Option<(u32, String)> {
        let (tag, text) = line.strip_prefix('[')?.split_once("] ")?;
        match tag {
            "准备" => return Some((2, text.into())),
            "bootloader" => return Some((91, "编译引导程序".into())),
            "封存" => return Some((96, text.into())),
            "完成" => return Some((98, text.into())),
            _ => {}
        }
        let (target, count) = tag.split_once(' ')?;
        if count == "链接" {
            return Some((
                self.start + self.span * 9 / 10,
                format!("{} · {text}", target.to_uppercase()),
            ));
        }
        let (done, total) = fraction(count)?;
        match target {
            "源码" => {
                let span = if self.compile { 12 } else { 87 };
                Some((3 + span * done / total, format!("{text}  {done}/{total}")))
            }
            "目标" if done > 0 => {
                self.start = 15 + 74 * (done - 1) / total;
                self.span = 74 / total;
                Some((self.start, format!("准备编译 {}", text.to_uppercase())))
            }
            _ => {
                let target = target.to_uppercase();
                if text.contains("链接完成") {
                    return Some((self.start + self.span, format!("{target} · 链接完成")));
                }
                let pct = self.start + self.span * 9 * done / (total * 10);
                let detail = if text.starts_with("增量") {
                    format!("{target} · {text}")
                } else {
                    format!("{target} · 编译源文件  {done}/{total}")
                };
                Some((pct, detail))
            }
        }
    }

    pub fn report(&mut self, line: &str) {
        let Some((percent, detail)) = self.step(line) else {
            return;
        };
        let Some(writer) = self.writer.as_mut() else {
            return;
        };
        self.percent = self.percent.max(percent).min(99);
        let event = json!({
            "jsonrpc":"2.0", "method":"job.progress",
            "params":{"requestId":self.id,"percent":self.percent,"detail":detail}
        });
        if writeln!(writer, "{event}")
            .and_then(|_| writer.flush())
            .is_err()
        {
            self.writer = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;

    #[test]
    fn dual_core_progress_uses_real_counts_and_waits_for_the_final_reply() {
        let mut data = Vec::new();
        let req = json!({"method":"project.build","id":12});
        let mut writer = Reporter::new(&req, &mut data);
        for line in [
            "[准备] 准备",
            "[源码 1/3] 校验",
            "[目标 1/2] cm7",
            "[cm7 12/45] 编译",
            "[cm7 链接] 链接固件镜像",
            "warning: ignore",
            "[目标 2/2] cm4",
            "[cm4 0/2] 编译",
            "[cm4 2/2] 编译",
            "[bootloader] 编译",
            "[封存] 打包",
            "[完成] 刷新",
        ] {
            writer.report(line);
        }
        let items = data
            .as_slice()
            .lines()
            .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(items.len(), 11);
        assert!(
            items
                .iter()
                .all(|v| v["method"] == "job.progress" && v["params"]["requestId"] == 12)
        );
        assert!(
            items[3]["params"]["detail"]
                .as_str()
                .unwrap()
                .contains("12/45")
        );
        let p: Vec<_> = items
            .iter()
            .map(|x| x["params"]["percent"].as_u64().unwrap())
            .collect();
        assert!(p.is_sorted());
        assert_eq!(p.last(), Some(&98));
    }
}
