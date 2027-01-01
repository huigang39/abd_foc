use crate::{auth::now_ms, store::StoreError};
use ring::rand::{SecureRandom, SystemRandom};
use rt_shared::cloud_sync::{
    AuthUser, CollabPublishRequest, CollabSessionEntry, format_collab_short_code,
    normalize_collab_short_code,
};
use std::{collections::BTreeMap, sync::Mutex};

const COLLAB_SESSION_TTL_MS: i64 = 90_000;
const MAX_ACTIVE_COLLAB_SESSIONS: usize = 512;
const MAX_TICKET_CHARS: usize = 16_384;

struct StoredSession {
    entry: CollabSessionEntry,
    ticket: String,
}

#[derive(Default)]
pub struct CollabLobby {
    sessions: Mutex<BTreeMap<String, StoredSession>>,
}

impl CollabLobby {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn publish(
        &self,
        user: &AuthUser,
        req: CollabPublishRequest,
    ) -> Result<CollabSessionEntry, StoreError> {
        let ticket = req.ticket.trim().to_owned();
        if !ticket.starts_with("rtlink1:") || ticket.len() < 20 || ticket.len() > MAX_TICKET_CHARS {
            return Err(StoreError::BadRequest(
                "无效的远程联调连接码 (须为有效的 rtlink1: 票据)".into(),
            ));
        }
        let machine_id = req.machine_id.trim().to_owned();
        if machine_id.is_empty() || machine_id.len() > 128 {
            return Err(StoreError::BadRequest("缺少有效的 machineId".into()));
        }
        let host_label = {
            let trimmed = req.host_label.trim();
            if trimmed.is_empty() {
                user.display_name.clone()
            } else {
                trimmed.chars().take(64).collect()
            }
        };
        let device_summary: String = req.device_summary.trim().chars().take(120).collect();
        let permission = match req.permission.trim() {
            "readonly" => "readonly".to_owned(),
            _ => "control".to_owned(),
        };

        let now = now_ms();
        let expires_at = now + COLLAB_SESSION_TTL_MS;
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| StoreError::Internal("联调大厅服务状态异常, 请重启后重试".into()))?;
        evict_expired(&mut guard, now);

        let requested_code = req
            .short_code
            .as_deref()
            .and_then(normalize_collab_short_code);

        let code = if let Some(ref existing_code) = requested_code
            && let Some(existing) = guard.get(existing_code)
            && existing.entry.owner_user_id == user.user_id
            && existing.entry.machine_id == machine_id
        {
            existing_code.clone()
        } else if let Some(found_code) = guard
            .iter()
            .find(|(_, s)| {
                s.entry.owner_user_id == user.user_id && s.entry.machine_id == machine_id
            })
            .map(|(k, _)| k.clone())
        {
            found_code
        } else {
            if guard.len() >= MAX_ACTIVE_COLLAB_SESSIONS {
                return Err(StoreError::Conflict(
                    "当前云端在线联调房间数已达上限".into(),
                ));
            }
            allocate_unique_code(&guard)?
        };

        let display_code = format_collab_short_code(&code);
        let entry = CollabSessionEntry {
            short_code: code.clone(),
            display_code,
            host_label,
            device_summary,
            permission,
            peer_count: req.peer_count,
            owner_user_id: user.user_id.clone(),
            owner_username: user.username.clone(),
            owner_display_name: user.display_name.clone(),
            machine_id,
            updated_at: now,
            expires_at,
            ticket: Some(ticket.clone()),
        };
        guard.insert(
            code,
            StoredSession {
                entry: CollabSessionEntry {
                    ticket: None,
                    ..entry.clone()
                },
                ticket,
            },
        );
        Ok(entry)
    }

    pub fn list_active(&self) -> Result<Vec<CollabSessionEntry>, StoreError> {
        let now = now_ms();
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| StoreError::Internal("联调大厅服务状态异常, 请重启后重试".into()))?;
        evict_expired(&mut guard, now);
        let mut list: Vec<CollabSessionEntry> = guard.values().map(|s| s.entry.clone()).collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(list)
    }

    pub fn resolve(&self, raw_code: &str) -> Result<CollabSessionEntry, StoreError> {
        let code = normalize_collab_short_code(raw_code)
            .ok_or_else(|| StoreError::BadRequest("无效的 6 位联调短码".into()))?;
        let now = now_ms();
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| StoreError::Internal("联调大厅服务状态异常, 请重启后重试".into()))?;
        evict_expired(&mut guard, now);
        let stored = guard
            .get(&code)
            .ok_or_else(|| StoreError::NotFound("未找到该联调短码, 或主机已结束远程共享".into()))?;
        let mut out = stored.entry.clone();
        out.ticket = Some(stored.ticket.clone());
        Ok(out)
    }

    pub fn remove(&self, user: &AuthUser, raw_code: &str) -> Result<bool, StoreError> {
        let code = normalize_collab_short_code(raw_code)
            .ok_or_else(|| StoreError::BadRequest("无效的 6 位联调短码".into()))?;
        let now = now_ms();
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| StoreError::Internal("联调大厅服务状态异常, 请重启后重试".into()))?;
        evict_expired(&mut guard, now);
        let Some(existing) = guard.get(&code) else {
            return Ok(false);
        };
        if existing.entry.owner_user_id != user.user_id && user.role != "admin" {
            return Err(StoreError::Forbidden(
                "仅会话创建者或管理员可关闭该联调房间".into(),
            ));
        }
        guard.remove(&code);
        Ok(true)
    }
}

fn evict_expired(map: &mut BTreeMap<String, StoredSession>, now: i64) {
    map.retain(|_, v| v.entry.expires_at > now);
}

fn allocate_unique_code(map: &BTreeMap<String, StoredSession>) -> Result<String, StoreError> {
    let rng = SystemRandom::new();
    for _ in 0..64 {
        let mut buf = [0u8; 4];
        rng.fill(&mut buf)
            .map_err(|_| StoreError::Internal("生成随机联调短码失败".into()))?;
        let num = 100_000 + (u32::from_le_bytes(buf) % 900_000);
        let candidate = format!("{num:06}");
        if !map.contains_key(&candidate) {
            return Ok(candidate);
        }
    }
    Err(StoreError::Internal("分配唯一联调短码失败".into()))
}
