use rt_shared::{
    cloud_sync, device_sn,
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
use std::{net::SocketAddr, path::PathBuf, process::ExitCode, sync::Arc};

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
        other => Err(format!(
            "未知命令 {other}, 运行 rtcloud --help 查看全部子命令"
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
