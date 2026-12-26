use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use sha2::{Digest, Sha256};
use std::{
    num::NonZeroU32,
    time::{SystemTime, UNIX_EPOCH},
};

const PBKDF2_ITERS: u32 = 100_000;
pub const TOKEN_TTL_MS: i64 = 90 * 24 * 60 * 60 * 1000;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..max_len {
        let x = if i < a.len() { a[i] } else { 0 };
        let y = if i < b.len() { b[i] } else { 0 };
        diff |= usize::from(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>, String> {
    if !input.len().is_multiple_of(2) {
        return Err("无效的十六进制字符串".into());
    }
    let mut out = Vec::with_capacity(input.len() / 2);
    for chunk in input.as_bytes().chunks_exact(2) {
        let s = std::str::from_utf8(chunk).map_err(|_| "无效的十六进制字符".to_owned())?;
        let val = u8::from_str_radix(s, 16).map_err(|_| "解析十六进制字节失败".to_owned())?;
        out.push(val);
    }
    Ok(out)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_encode(&Sha256::digest(bytes))
}

pub fn normalize_username(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() < 2 || trimmed.len() > 64 {
        return Err("用户名长度须在 2 到 64 个字符之间".into());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err("用户名仅支持字母, 数字, 下划线, 中划线和点号".into());
    }
    Ok(trimmed)
}

pub fn validate_password(password: &str) -> Result<(), String> {
    if password.chars().count() < 6 {
        return Err("密码长度不能少于 6 位".into());
    }
    if password.len() > 256 {
        return Err("密码长度超过限制".into());
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let rng = SystemRandom::new();
    let mut salt = [0u8; 16];
    rng.fill(&mut salt)
        .map_err(|_| "生成密码随机盐失败".to_owned())?;
    let mut derived = [0u8; 32];
    let iters = NonZeroU32::new(PBKDF2_ITERS).ok_or_else(|| "PBKDF2 迭代次数无效".to_owned())?;
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iters,
        &salt,
        password.as_bytes(),
        &mut derived,
    );
    Ok(format!(
        "pbkdf2${PBKDF2_ITERS}${}${}",
        hex_encode(&salt),
        hex_encode(&derived)
    ))
}

pub async fn hash_password_async(password: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| format!("密码哈希任务异常: {e}"))?
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2" {
        return false;
    }
    let Ok(iters_val) = parts[1].parse::<u32>() else {
        return false;
    };
    let Some(iters) = NonZeroU32::new(iters_val) else {
        return false;
    };
    let Ok(salt) = hex_decode(parts[2]) else {
        return false;
    };
    let Ok(expected) = hex_decode(parts[3]) else {
        return false;
    };
    pbkdf2::verify(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iters,
        &salt,
        password.as_bytes(),
        &expected,
    )
    .is_ok()
}

pub async fn verify_password_async(password: String, stored: String) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || verify_password(&password, &stored))
        .await
        .map_err(|e| format!("密码校验任务异常: {e}"))
}

pub fn generate_token() -> Result<(String, String), String> {
    let rng = SystemRandom::new();
    let mut raw = [0u8; 32];
    rng.fill(&mut raw)
        .map_err(|_| "生成登录令牌失败".to_owned())?;
    let token = format!("rtct_{}", URL_SAFE_NO_PAD.encode(raw));
    let hash = sha256_hex(token.as_bytes());
    Ok((token, hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_password() {
        let h = hash_password("secret123").unwrap();
        assert!(verify_password("secret123", &h));
        assert!(!verify_password("wrong123", &h));
    }

    #[test]
    fn validates_username_rules() {
        assert_eq!(normalize_username(" Zhang.San_1 ").unwrap(), "zhang.san_1");
        assert!(normalize_username("a").is_err());
        assert!(normalize_username("bad/name").is_err());
    }

    #[test]
    fn compares_bytes_in_constant_time() {
        assert!(constant_time_eq(b"TEAM-2026", b"TEAM-2026"));
        assert!(constant_time_eq(b"", b""));
        assert!(!constant_time_eq(b"TEAM-2026", b"TEAM-2027"));
        assert!(!constant_time_eq(b"TEAM-2026", b"TEAM-202"));
        assert!(!constant_time_eq(b"", b"TEAM-2026"));
    }
}
