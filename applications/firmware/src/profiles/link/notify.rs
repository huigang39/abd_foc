use serde_json::{Value, json};
use std::{
    cell::LazyCell,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    path::Path,
    time::Duration,
};

const SCOPE: &str = "rtscope/rtscope-daemon.json";
const LINK: &str = "rtlink/sessions/rtlink-daemon.json";

fn sync_at(root: &Path, view: impl FnOnce() -> Value, base_dir: &Path) {
    let project = LazyCell::new(view);
    send_daemon_rpc(&root.join(SCOPE), "scope.apply_profile", || {
        background_profile_params(crate::rtscope_profile::build_rtscope_profile(&project))
    });
    send_daemon_rpc(&root.join(LINK), "profile.apply", || {
        let mut profile = super::build_rtlink_profile(&project, None);
        profile["baseDir"] = json!(base_dir.display().to_string());
        background_profile_params(profile)
    });
}

pub(crate) fn sync_running_daemons(view: impl FnOnce() -> Value, base_dir: &Path) {
    if !cfg!(test) {
        sync_at(&std::env::temp_dir(), view, base_dir);
    }
}

fn background_profile_params(profile: Value) -> Value {
    let mut params = json!({ "background": true });
    params["profile"] = profile;
    params
}

pub fn notify_local_daemons(
    rtlink_path: Option<&Path>,
    rtlink_inline: Option<&Value>,
    rtscope_path: Option<&Path>,
    rtscope_inline: Option<&Value>,
) {
    if cfg!(test) {
        return;
    }
    let root = std::env::temp_dir();
    for (file, path, inline, load, apply) in [
        (
            SCOPE,
            rtscope_path,
            rtscope_inline,
            "scope.load_profile",
            "scope.apply_profile",
        ),
        (
            LINK,
            rtlink_path,
            rtlink_inline,
            "profile.load",
            "profile.apply",
        ),
    ] {
        if let Some(path) = path.filter(|p| p.is_file()) {
            send_daemon_rpc(
                &root.join(file),
                load,
                || json!({"path": path.display().to_string(), "background": true}),
            );
        } else if let Some(inline) = inline {
            send_daemon_rpc(&root.join(file), apply, || {
                background_profile_params(inline.clone())
            });
        }
    }
}

fn send_daemon_rpc(disc_file: &Path, method: &str, params: impl FnOnce() -> Value) {
    let Ok(bytes) = std::fs::read(disc_file) else {
        return;
    };
    let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(port) = doc["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
        return;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(80),
    ) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
    let mut msg = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": null
    });
    msg["params"] = params();
    if writeln!(stream, "{msg}").is_ok() && stream.flush().is_ok() {
        let mut reader = BufReader::new(stream);
        let mut ack = String::new();
        let _ = reader.read_line(&mut ack);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs, net::TcpListener};

    #[test]
    fn no_project_work_for_missing_or_invalid_sessions() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(LINK);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, r#"{"port":65536}"#).unwrap();
        sync_at(
            root.path(),
            || panic!("unexpected profile request"),
            root.path(),
        );
    }

    #[test]
    fn both_daemons_share_the_same_view_and_receive_their_own_profile() {
        let root = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        for file in [SCOPE, LINK] {
            let path = root.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, json!({"port":port}).to_string()).unwrap();
        }
        let calls = Cell::new(0);
        let project = crate::build_view(&crate::configuration::load_empty_template());
        let base = root.path();
        let receiver = std::thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let mut messages = Vec::new();
            let started = std::time::Instant::now();
            while messages.len() < 2 && started.elapsed() < Duration::from_secs(5) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let _ = writeln!(stream, "ok");
                messages.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            messages
        });
        sync_at(
            base,
            || {
                calls.set(calls.get() + 1);
                project.clone()
            },
            base,
        );
        let messages = receiver.join().unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["method"], "scope.apply_profile");
        assert_eq!(messages[0]["params"]["background"], true);
        assert_eq!(
            messages[0]["params"]["profile"],
            crate::rtscope_profile::build_rtscope_profile(&project)
        );
        assert_eq!(messages[1]["method"], "profile.apply");
        assert_eq!(messages[1]["params"]["background"], true);
        let mut link = super::super::build_rtlink_profile(&project, None);
        link["baseDir"] = json!(base.display().to_string());
        assert_eq!(messages[1]["params"]["profile"], link);
    }
}
