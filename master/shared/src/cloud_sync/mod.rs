#[cfg(feature = "cloud-sync")]
pub mod client;
#[cfg(feature = "cloud-schema")]
pub mod config;
pub mod protocol;
pub mod rtblk;
#[cfg(feature = "cloud-schema")]
pub mod schema;

#[cfg(feature = "cloud-sync")]
pub use client::{
    check_health, fetch_doc_blob, fetch_me, fetch_session_blocks, fetch_session_blocks_by_uuid,
    fetch_users, login_account, logout_account, pull, push, register_account, sync_now,
};
#[cfg(feature = "cloud-schema")]
pub use config::{
    clear_auth_session, load_config, save_auth_session, save_server_settings, sync_status,
};
pub use protocol::*;
#[cfg(feature = "cloud-schema")]
pub use schema::{
    SCHEMA_SQL, ensure_schema, get_state, machine_id, new_uuid_v7, now_ms, open_ro, open_rw,
    set_state,
};
