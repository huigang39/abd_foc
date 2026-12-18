use super::*;

fn step(line: &str) -> Option<(u8, &str)> {
    let (tag, text) = line.strip_prefix('[')?.split_once("] ")?;
    let (stage, count) = tag.split_once(' ').unwrap_or((tag, ""));
    let (base, width) = match stage {
        "准备" => (2, 0),
        "调试器" | "探针" => (4, 0),
        "连接" => (7, 0),
        "下载" => (12, 0),
        "比较" => (12, 5),
        "擦除" => (17, 15),
        "写入" => (32, 43),
        "校验" => (75, 10),
        "读回校验" => (85, 8),
        "复位" => (93, 1),
        "参数" => (94, 5),
        "完成" => (99, 0),
        _ => return None,
    };
    let ratio = count
        .split_once('/')
        .and_then(|(a, b)| {
            let a = a.parse::<u64>().ok()?;
            let b = b.parse::<u64>().ok()?;
            (a <= b && b > 0).then(|| a as f64 / b as f64)
        })
        .unwrap_or(0.0);
    Some((base + (width as f64 * ratio) as u8, text))
}

pub(super) fn dispatch(
    shared: &Mutex<RtlinkDaemonState>,
    req: &Value,
    writer: &mut (impl Write + Send),
) -> Value {
    let Ok(mut state) = shared.lock() else {
        return json!({"jsonrpc":"2.0","id":req["id"],"error":{"code":-32603,"message":"设备服务状态不可用"}});
    };
    let output = Mutex::new((Some(writer), 0u8));
    rpc::handle_with_progress(&mut state, req, &|line| {
        let Some((pct, detail)) = step(line) else {
            return;
        };
        let Ok(mut guard) = output.lock() else { return };
        let (sink, percent) = &mut *guard;
        if pct < *percent {
            return;
        }
        *percent = pct;
        let Some(out) = sink.as_mut() else { return };
        let event = json!({"jsonrpc":"2.0","method":"job.progress",
            "params":{"requestId":req["id"],"percent":pct,"detail":detail}});
        if writeln!(out, "{event}").and_then(|_| out.flush()).is_err() {
            *sink = None;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reported_stages_advance_by_written_and_verified_amount() {
        let stages = [
            "[准备] 检查",
            "[连接] 调试器",
            "[下载] 写入",
            "[擦除 95/100] 擦除",
            "[写入 0/100] 写入",
            "[写入 65/100] 写入",
            "[校验 70/100] 校验",
            "[读回校验 50/200] 校验",
            "[复位 1/1] 启动",
            "[参数 1/4] 应用",
            "[参数 3/4] 回读",
            "[完成 1/1] 完成",
        ];
        let values = stages.map(|line| step(line).unwrap().0);
        assert!(values.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(values[5], 59);
        assert_eq!(values[7], 87);
        assert!(values[11] < 100);
        assert!(step("other output").is_none());
    }
}
