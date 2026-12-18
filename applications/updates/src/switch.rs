use super::*;
use std::{
    process::{Command, ExitCode},
    sync::OnceLock,
};

// The starter retains this lock until the selected GUI exits. A second GUI
// cannot consume a pending change or mark a live, slow startup as failed.
static SESSION: OnceLock<fs::File> = OnceLock::new();

impl Store {
    fn fail(&self, version: &Version, why: &str) {
        let _ = self.change(|s| {
            if s.trial.as_ref() == Some(version) {
                s.trial = None;
            } else if s.active.as_ref() == Some(version) {
                s.active = Some(self.root.version.clone());
                s.previous = None;
            } else {
                return Ok(());
            }
            s.paused = true;
            s.notice = format!(
                "{version} {why}，已退回 {}，自动更新已暂停",
                s.active.as_ref().unwrap()
            );
            Ok(())
        });
    }
    pub(super) fn select(&self, gui: bool) -> Result<Version> {
        if !gui {
            let s = self.state()?;
            return Ok(s.trial.or(s.active).unwrap());
        }
        self.change(|s| {
            if let Some(failed) = s.trial.take() {
                s.paused = true;
                s.notice = format!(
                    "{failed} 启动未通过，已退回 {}，自动更新已暂停",
                    s.active.as_ref().unwrap()
                );
            } else if let Some(next) = s.pending.take() {
                if next == self.root.version {
                    s.previous = s.active.replace(next);
                    s.notice = "已切换到安装版".into();
                } else {
                    s.trial = Some(next);
                    s.notice = "正在验证新版启动".into();
                }
            }
            Ok(s.trial.clone().or_else(|| s.active.clone()).unwrap())
        })
    }
    pub(super) fn accept(&self, v: &Version) -> Result<()> {
        self.change(|s| {
            if s.trial.as_ref() == Some(v) {
                s.previous = s.active.replace(v.clone());
                s.trial = None;
                s.notice = format!("已切换至 {v}");
            }
            Ok(())
        })
    }
}

pub fn route(tool: &str, gui: bool) -> Option<ExitCode> {
    let exe = std::env::current_exe().ok()?;
    if !exe.parent()?.join(ROOT_FILE).is_file() {
        return None;
    }
    let store = Store::installed()?;
    let owner = gui
        && store
            .lock("running.lock")
            .is_ok_and(|f| SESSION.set(f).is_ok());
    let mut chosen = store.select(owner).ok()?;
    if chosen == store.root.version {
        return None;
    }
    let dir = match store.verified(&chosen) {
        Ok(p) => p,
        Err(_) => {
            if !owner {
                return Some(ExitCode::FAILURE);
            }
            store.fail(&chosen, "文件校验失败");
            chosen = store.select(false).ok()?;
            if chosen == store.root.version {
                return None;
            }
            store.verified(&chosen).ok()?
        }
    };
    let mut cmd = Command::new(dir.join(format!("{tool}.exe")));
    cmd.env(BASE, &store.base).args(std::env::args_os().skip(1));
    match cmd.status() {
        Ok(status) => {
            if owner
                && store
                    .state()
                    .is_ok_and(|s| s.trial.as_ref() == Some(&chosen))
            {
                store.fail(&chosen, "启动未通过");
                if !status.success() {
                    return route(tool, false);
                }
            }
            Some(ExitCode::from(
                status.code().unwrap_or(1).clamp(0, 255) as u8
            ))
        }
        Err(_) => {
            if owner {
                store.fail(&chosen, "无法启动");
                return route(tool, false);
            }
            Some(ExitCode::FAILURE)
        }
    }
}
/// Called only by the workbench once all three services have returned.
pub fn ready(healthy: bool) {
    let Some(store) = Store::installed() else {
        return;
    };
    let current = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned));
    let _ = std::thread::Builder::new()
        .name("rtstudio-update".into())
        .spawn(move || {
            if let Ok(s) = store.state()
                && let Some(v) = s.trial
            {
                if current.as_ref() != Some(&store.home.join(v.to_string())) {
                    return;
                }
                if !healthy {
                    store.fail(&v, "配套工具启动失败");
                    return;
                }
                if store.accept(&v).is_err() {
                    return;
                }
            }
            if healthy {
                let _ = store.check(true);
            }
        });
}
