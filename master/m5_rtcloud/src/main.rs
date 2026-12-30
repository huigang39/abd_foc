use rt_shared::{
    cloud_sync::{self, CollabPublishRequest, normalize_collab_short_code},
    device_sn,
    shm::ShmCommandClient,
    terminal::options::{find_option, required_option},
};
use rtcloud::{
    api::{AppState, build_router},
    local_fs::LocalFsStore,
    postgres::PostgresStore,
    s3::{S3Config, S3Store},
    sqlite_store::SqliteStore,
    store::{MetadataBackend, ObjectBackend},
};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::PathBuf, process::ExitCode, sync::Arc, time::Duration};

fn env_opt(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn default_db_path(args: &[String]) -> PathBuf {
    if let Some(db) = find_option(args, "--db") {
        return PathBuf::from(db);
    }
    PathBuf::from(device_sn::DATA_DIR).join(device_sn::DB_FILE)
}

fn print_help() {
    println!(
        "rtcloud - ABD-FOC 云端同步服务与命令行客户端\n\
\n\
用法:\n\
  rtcloud [serve] [--bind <0.0.0.0:8787>]              启动云端同步服务端\n\
  rtcloud register --url <URL> --username <U> --password <P> [--display-name <N>] [--invite-code <C>] [--db <PATH>]\n\
  rtcloud login --url <URL> --username <U> --password <P> [--db <PATH>]\n\
  rtcloud logout [--db <PATH>]\n\
  rtcloud whoami [--db <PATH>]\n\
  rtcloud users [--db <PATH>]\n\
  rtcloud status [--db <PATH>]\n\
  rtcloud health [--url <URL>] [--db <PATH>]\n\
  rtcloud sync [--db <PATH>]                           双向增量同步 (push + pull)\n\
  rtcloud push [--db <PATH>]                           仅推送本地变更\n\
  rtcloud pull [--db <PATH>]                           仅拉取云端增量\n\
  rtcloud fetch-blocks --session <ID|UUID> [--db <PATH>] 按需拉取远端会话波形包\n\
  rtcloud fetch-doc --sha256 <SHA256> [--db <PATH>]    按需拉取远端型号资料\n\
  rtcloud collab list [--db <PATH>]                    列出团队当前在线的远程联调房间\n\
  rtcloud collab resolve <6位短码> [--db <PATH>]       解析云端 6 位联调短码获取连接票据\n\
  rtcloud collab host [--readonly] [--no-watchdog] [--no-cloud] [--shm <PATH>] [--db <PATH>]\n\
  rtcloud collab join <连接码或6位短码> [--shm <PATH>] [--db <PATH>]\n\
  rtcloud collab status [--shm <PATH>]                 查看本机远程联调状态与延迟\n\
  rtcloud collab takeover [--shm <PATH>]               本机一键夺权并安全失能停机\n\
  rtcloud collab stop [--shm <PATH>] [--db <PATH>]     关闭远程共享或退出远端联调\n\
\n\
默认本地数据库路径: {}/{}",
        device_sn::DATA_DIR,
        device_sn::DB_FILE
    );
}

fn run_client_command(command: &str, args: &[String]) -> Result<Value, String> {
    let db_path = default_db_path(args);
    match command {
        "status" => {
            let st = cloud_sync::sync_status(&db_path)?;
            serde_json::to_value(st).map_err(|e| e.to_string())
        }
        "health" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let url = find_option(args, "--url").unwrap_or(cfg.server_url);
            let h = cloud_sync::check_health(&url)?;
            serde_json::to_value(h).map_err(|e| e.to_string())
        }
        "register" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let url = find_option(args, "--url")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(cfg.server_url);
            if url.trim().is_empty() {
                return Err("请通过 --url 指定云端服务地址".into());
            }
            let username = required_option(args, "--username")?;
            let password = required_option(args, "--password")?;
            let display_name = find_option(args, "--display-name");
            let invite_code = find_option(args, "--invite-code");
            let saved = cloud_sync::register_account(
                &db_path,
                &url,
                &username,
                &password,
                display_name.as_deref(),
                invite_code.as_deref(),
                true,
            )?;
            Ok(json!({
                "ok": true,
                "serverUrl": saved.server_url,
                "userId": saved.user_id,
                "username": saved.username,
                "displayName": saved.display_name,
                "role": saved.user_role
            }))
        }
        "login" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let url = find_option(args, "--url")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(cfg.server_url);
            if url.trim().is_empty() {
                return Err("请通过 --url 指定云端服务地址".into());
            }
            let username = required_option(args, "--username")?;
            let password = required_option(args, "--password")?;
            let saved = cloud_sync::login_account(&db_path, &url, &username, &password, true)?;
            Ok(json!({
                "ok": true,
                "serverUrl": saved.server_url,
                "userId": saved.user_id,
                "username": saved.username,
                "displayName": saved.display_name,
                "role": saved.user_role
            }))
        }
        "logout" => {
            cloud_sync::logout_account(&db_path)?;
            Ok(json!({ "ok": true, "loggedIn": false }))
        }
        "whoami" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let me = cloud_sync::fetch_me(&cfg)?;
            serde_json::to_value(me).map_err(|e| e.to_string())
        }
        "users" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let list = cloud_sync::fetch_users(&cfg)?;
            serde_json::to_value(list).map_err(|e| e.to_string())
        }
        "push" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let rep = cloud_sync::push(&db_path, &cfg)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }
        "pull" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let rep = cloud_sync::pull(&db_path, &cfg)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }
        "sync" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let rep = cloud_sync::sync_now(&db_path, &cfg)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }
        "fetch-blocks" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let target = required_option(args, "--session")?;
            let downloaded = if let Ok(id) = target.parse::<i64>() {
                cloud_sync::fetch_session_blocks(&db_path, &cfg, id)?
            } else {
                cloud_sync::fetch_session_blocks_by_uuid(&db_path, &cfg, &target)?
            };
            Ok(json!({ "ok": true, "session": target, "downloaded": downloaded }))
        }
        "fetch-doc" => {
            let cfg = cloud_sync::load_config(&db_path)?;
            let sha256 = required_option(args, "--sha256")?;
            let downloaded = cloud_sync::fetch_doc_blob(&db_path, &cfg, &sha256)?;
            Ok(json!({ "ok": true, "sha256": sha256, "downloaded": downloaded }))
        }
        "collab" => run_collab_command(&db_path, &args[1..]),
        other => Err(format!(
            "未知命令 {other}, 运行 rtcloud --help 查看全部子命令"
        )),
    }
}

fn default_rtlink_shm_path(args: &[String]) -> PathBuf {
    if let Some(p) = find_option(args, "--shm") {
        return PathBuf::from(p);
    }
    std::env::temp_dir()
        .join("rtlink")
        .join("sessions")
        .join("rtlink-daemon.shm")
}

fn call_local_rtlink(args: &[String], action: &str, params: Value) -> Result<Value, String> {
    let shm_path = default_rtlink_shm_path(args);
    let client = ShmCommandClient::open(&shm_path).map_err(|e| {
        format!(
            "无法连接本机运行中的上位机或 rtlink 服务 ({}): {e}",
            shm_path.display()
        )
    })?;
    client.call_action(action, &params, Duration::from_secs(20))
}

fn positional_arg<'a>(args: &'a [String], start_idx: usize) -> Option<&'a str> {
    let mut skip_next = false;
    for item in args.iter().skip(start_idx) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if matches!(
            item.as_str(),
            "--db"
                | "--shm"
                | "--code"
                | "--ticket"
                | "--host-label"
                | "--device"
                | "--permission"
                | "--short-code"
                | "--label"
        ) {
            skip_next = true;
            continue;
        }
        if !item.starts_with('-') {
            return Some(item.as_str());
        }
    }
    None
}

fn run_collab_command(db_path: &PathBuf, sub_args: &[String]) -> Result<Value, String> {
    let sub = sub_args.first().map(String::as_str).unwrap_or("status");
    let has_flag = |flag: &str| sub_args.iter().any(|a| a == flag);
    match sub {
        "list" => {
            let cfg = cloud_sync::load_config(db_path)?;
            let sessions = cloud_sync::list_collab_sessions(&cfg)?;
            Ok(json!({
                "ok": true,
                "serverUrl": cfg.normalized_url(),
                "sessions": sessions,
            }))
        }
        "resolve" => {
            let cfg = cloud_sync::load_config(db_path)?;
            let raw_code = find_option(sub_args, "--code")
                .or_else(|| positional_arg(sub_args, 1).map(str::to_owned))
                .ok_or_else(|| {
                    "请指定 6 位联调短码 (例如 rtcloud collab resolve 628-419)".to_owned()
                })?;
            let entry = cloud_sync::resolve_collab_session(&cfg, &raw_code)?;
            serde_json::to_value(entry).map_err(|e| e.to_string())
        }
        "publish" => {
            let cfg = cloud_sync::load_config(db_path)?;
            let ticket = required_option(sub_args, "--ticket")?;
            let conn = cloud_sync::open_rw(db_path)?;
            let mid = cloud_sync::machine_id(&conn)?;
            drop(conn);
            let host_label = find_option(sub_args, "--host-label")
                .or_else(|| {
                    std::env::var("COMPUTERNAME")
                        .or_else(|_| std::env::var("HOSTNAME"))
                        .ok()
                })
                .unwrap_or_else(|| "ABD-FOC".into());
            let device_summary = find_option(sub_args, "--device").unwrap_or_default();
            let permission =
                find_option(sub_args, "--permission").unwrap_or_else(|| "control".into());
            let short_code = find_option(sub_args, "--short-code");
            let entry = cloud_sync::publish_collab_session(
                &cfg,
                &CollabPublishRequest {
                    short_code,
                    ticket,
                    host_label,
                    device_summary,
                    permission,
                    peer_count: 0,
                    machine_id: mid,
                },
            )?;
            serde_json::to_value(entry).map_err(|e| e.to_string())
        }
        "unpublish" => {
            let cfg = cloud_sync::load_config(db_path)?;
            let code = find_option(sub_args, "--code")
                .or_else(|| positional_arg(sub_args, 1).map(str::to_owned))
                .ok_or_else(|| "请通过 --code 指定要下线的 6 位联调短码".to_owned())?;
            let removed = cloud_sync::unpublish_collab_session(&cfg, &code)?;
            Ok(json!({ "ok": true, "removed": removed }))
        }
        "host" => {
            let permission = if has_flag("--readonly") {
                "readonly"
            } else {
                "control"
            };
            let watchdog = !has_flag("--no-watchdog");
            let publish_cloud = !has_flag("--no-cloud");
            let local_only = has_flag("--local-only");
            call_local_rtlink(
                sub_args,
                "remote.host_start",
                json!({
                    "permission": permission,
                    "watchdogEnabled": watchdog,
                    "publishCloud": publish_cloud,
                    "localOnly": local_only,
                    "dbPath": db_path.display().to_string(),
                }),
            )
        }
        "join" => {
            let raw = find_option(sub_args, "--ticket")
                .or_else(|| find_option(sub_args, "--code"))
                .or_else(|| positional_arg(sub_args, 1).map(str::to_owned))
                .ok_or_else(|| "请传入 rtlink1: 连接码或 6 位云端联调短码".to_owned())?;
            let resolved_ticket = if !raw.contains("rtlink1:")
                && let Some(code) = normalize_collab_short_code(&raw)
            {
                let cfg = cloud_sync::load_config(db_path)?;
                let entry = cloud_sync::resolve_collab_session(&cfg, &code)?;
                entry
                    .ticket
                    .ok_or_else(|| "云端联调房间未返回有效连接票据".to_owned())?
            } else {
                raw
            };
            let label = find_option(sub_args, "--label");
            let local_only = has_flag("--local-only");
            call_local_rtlink(
                sub_args,
                "remote.join",
                json!({
                    "ticket": resolved_ticket,
                    "clientLabel": label,
                    "localOnly": local_only,
                    "dbPath": db_path.display().to_string(),
                }),
            )
        }
        "status" => call_local_rtlink(sub_args, "remote.status", json!({})),
        "takeover" => call_local_rtlink(sub_args, "remote.takeover_stop", json!({})),
        "stop" | "leave" => call_local_rtlink(sub_args, "remote.stop", json!({})),
        other => Err(format!(
            "未知的 collab 子命令 {other}, 支持: list, resolve, publish, unpublish, host, join, status, takeover, stop"
        )),
    }
}

async fn run_server(args: &[String]) -> Result<(), String> {
    let bind = find_option(args, "--bind")
        .or_else(|| env_opt("RTCLOUD_BIND"))
        .unwrap_or_else(|| "0.0.0.0:8787".to_owned());
    let invite_code = find_option(args, "--invite-code").or_else(|| env_opt("RTCLOUD_INVITE_CODE"));

    let metadata = if let Some(db_url) = env_opt("DATABASE_URL") {
        let pg = PostgresStore::connect(&db_url)
            .await
            .map_err(|e| format!("连接 PostgreSQL 失败: {e}"))?;
        MetadataBackend::Postgres(pg)
    } else {
        let sqlite_path = env_opt("RTCLOUD_SQLITE_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("./rtcloud_data/metadata.sqlite3"));
        let sq =
            SqliteStore::open(&sqlite_path).map_err(|e| format!("打开元数据 SQLite 失败: {e}"))?;
        MetadataBackend::Sqlite(sq)
    };

    let objects = if let (Some(endpoint), Some(bucket), Some(access_key), Some(secret_key)) = (
        env_opt("S3_ENDPOINT"),
        env_opt("S3_BUCKET"),
        env_opt("S3_ACCESS_KEY"),
        env_opt("S3_SECRET_KEY"),
    ) {
        let region = env_opt("S3_REGION").unwrap_or_else(|| "us-east-1".to_owned());
        let path_style = env_opt("S3_PATH_STYLE")
            .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(true);
        let s3 = S3Store::new(S3Config {
            endpoint,
            bucket,
            region,
            access_key,
            secret_key,
            path_style,
        })
        .map_err(|e| format!("初始化 S3 存储失败: {e}"))?;
        if env_opt("S3_AUTO_CREATE_BUCKET")
            .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(true)
        {
            s3.ensure_bucket()
                .await
                .map_err(|e| format!("初始化 S3 存储桶失败: {e}"))?;
        }
        ObjectBackend::S3(s3)
    } else {
        let objects_dir = env_opt("RTCLOUD_OBJECTS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("./rtcloud_data/objects"));
        let fs =
            LocalFsStore::new(objects_dir).map_err(|e| format!("初始化本地对象存储失败: {e}"))?;
        ObjectBackend::LocalFs(fs)
    };

    let storage_label = format!("{}+{}", metadata.kind_name(), objects.kind_name());
    let state = Arc::new(AppState {
        metadata,
        objects,
        invite_code,
    });
    let app = build_router(state);
    let addr: SocketAddr = bind
        .parse()
        .map_err(|e| format!("无效的监听地址 {bind}: {e}"))?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("绑定端口 {addr} 失败: {e}"))?;
    let bound = listener
        .local_addr()
        .map_err(|e| format!("获取实际监听地址失败: {e}"))?;
    println!("rtcloud listening on http://{bound} ({storage_label})");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| format!("运行 HTTP 服务失败: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);

    match first {
        Some("-h" | "--help" | "help") => {
            print_help();
            ExitCode::SUCCESS
        }
        None | Some("serve") => {
            let server_args = if first == Some("serve") {
                &args[1..]
            } else {
                &args[..]
            };
            let rt = match tokio::runtime::Runtime::new() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("启动异步运行时失败: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match rt.block_on(run_server(server_args)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        Some(cmd) => match run_client_command(cmd, &args) {
            Ok(doc) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| doc.to_string())
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("{}", json!({ "error": err }));
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_command_reports_unconfigured_for_new_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("abd_foc.sqlite3");
        let args = vec![
            "status".to_owned(),
            "--db".to_owned(),
            db.display().to_string(),
        ];
        let out = run_client_command("status", &args).unwrap();
        assert_eq!(out["loggedIn"], false);
    }

    #[test]
    fn rejects_removed_now_alias() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("abd_foc.sqlite3");
        let args = vec![
            "now".to_owned(),
            "--db".to_owned(),
            db.display().to_string(),
        ];
        assert!(run_client_command("now", &args).is_err());
    }
}
