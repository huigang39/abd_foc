use serde_json::{Value, json};
use std::{cell::LazyCell, path::Path, time::Duration};

const SCOPE_SHM: &str = "rtscope/rtscope-daemon.shm";
const LINK_SHM: &str = "rtlink/sessions/rtlink-daemon.shm";

fn sync_at(
    root: &Path,
    view: impl FnOnce() -> Value,
    base_dir: &Path,
    devices_dir: &Path,
    data_dir: &Path,
    project_unsaved: bool,
) {
    let project = LazyCell::new(view);
    send_daemon_shm(&root.join(SCOPE_SHM), "scope.configure", || {
        background_profile_params(crate::rtscope_profile::build_rtscope_profile(&project))
    });
    send_daemon_shm(&root.join(LINK_SHM), "device.load_description", || {
        let mut profile = super::build_rtlink_profile(&project, None);
        profile["baseDir"] = json!(base_dir.display().to_string());
        profile["devicesDir"] = json!(devices_dir.display().to_string());
        profile["dataDir"] = json!(data_dir.display().to_string());
        if project_unsaved {
            profile["projectUnsaved"] = json!(true);
        }
        background_profile_params(profile)
    });
}

pub(crate) fn sync_running_daemons(
    view: impl FnOnce() -> Value,
    base_dir: &Path,
    devices_dir: &Path,
    data_dir: &Path,
    project_unsaved: bool,
) {
    if !cfg!(test) {
        sync_at(
            &std::env::temp_dir(),
            view,
            base_dir,
            devices_dir,
            data_dir,
            project_unsaved,
        );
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
    for (file, path, inline, action) in [
        (SCOPE_SHM, rtscope_path, rtscope_inline, "scope.configure"),
        (
            LINK_SHM,
            rtlink_path,
            rtlink_inline,
            "device.load_description",
        ),
    ] {
        if let Some(path) = path.filter(|p| p.is_file()) {
            send_daemon_shm(
                &root.join(file),
                action,
                || json!({"path": path.display().to_string(), "background": true}),
            );
        } else if let Some(inline) = inline {
            send_daemon_shm(&root.join(file), action, || {
                background_profile_params(inline.clone())
            });
        }
    }
}

fn send_daemon_shm(shm_file: &Path, action: &str, params: impl FnOnce() -> Value) {
    if !shm_file.is_file() {
        return;
    }
    let Ok(client) = rt_shared::shm::ShmCommandClient::open(shm_file) else {
        return;
    };
    let payload = params();
    let _ = client.call_action(action, &payload, Duration::from_millis(250));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        fs,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
    };

    #[test]
    fn no_project_work_for_missing_or_invalid_sessions() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(LINK_SHM);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"invalid").unwrap();
        sync_at(
            root.path(),
            || panic!("unexpected profile request"),
            root.path(),
            root.path(),
            root.path(),
            false,
        );
    }

    #[test]
    fn both_daemons_share_the_same_view_and_receive_their_own_profile() {
        let root = tempfile::tempdir().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let received = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
        let mut workers = Vec::new();
        for file in [SCOPE_SHM, LINK_SHM] {
            let path = root.path().join(file);
            let srv = rt_shared::shm::ShmCommandServer::create_with_caps(&path, 512, 524288, 65536)
                .unwrap();
            let stop_bg = Arc::clone(&stop);
            let sink = Arc::clone(&received);
            workers.push(std::thread::spawn(move || {
                srv.serve_actions(&stop_bg, |action, params, _| {
                    sink.lock()
                        .unwrap()
                        .push((action.to_owned(), params.clone()));
                    Ok(json!({"ok": true}))
                });
            }));
        }
        let calls = Cell::new(0);
        let project = crate::build_view(&crate::configuration::load_empty_template());
        let base = root.path();
        sync_at(
            base,
            || {
                calls.set(calls.get() + 1);
                project.clone()
            },
            base,
            base,
            base,
            false,
        );
        stop.store(true, Ordering::Release);
        for w in workers {
            w.join().unwrap();
        }
        let messages = received.lock().unwrap().clone();
        assert_eq!(calls.get(), 1);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].0, "scope.configure");
        assert_eq!(messages[0].1["background"], true);
        assert_eq!(
            messages[0].1["profile"],
            crate::rtscope_profile::build_rtscope_profile(&project)
        );
        assert_eq!(messages[1].0, "device.load_description");
        assert_eq!(messages[1].1["background"], true);
        let mut link = super::super::build_rtlink_profile(&project, None);
        link["baseDir"] = json!(base.display().to_string());
        link["devicesDir"] = json!(base.display().to_string());
        link["dataDir"] = json!(base.display().to_string());
        assert_eq!(messages[1].1["profile"], link);
    }
}
