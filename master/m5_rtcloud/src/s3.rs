use crate::{
    auth::{hex_encode, sha256_hex},
    store::StoreError,
};
use bytes::Bytes;
use chrono::Utc;
use reqwest::Client;
use ring::hmac;
use url::Url;

#[derive(Clone, Debug)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
    pub path_style: bool,
}

pub struct S3Store {
    client: Client,
    cfg: S3Config,
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&k, data).as_ref().to_vec()
}

fn uri_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn build_object_url(cfg: &S3Config, key: &str) -> Result<(String, String, String), StoreError> {
    let base = Url::parse(cfg.endpoint.trim_end_matches('/'))
        .map_err(|e| StoreError::Internal(format!("无效的 S3_ENDPOINT: {e}")))?;
    let host_only = base
        .host_str()
        .ok_or_else(|| StoreError::Internal("S3_ENDPOINT 缺少主机名".into()))?;
    let port_suffix = base.port().map(|p| format!(":{p}")).unwrap_or_default();
    let clean_key = key.trim_start_matches('/');
    if clean_key.contains('\\') || clean_key.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(StoreError::BadRequest("无效的 S3 对象存储键路径".into()));
    }
    if cfg.path_style {
        let host = format!("{host_only}{port_suffix}");
        let canonical_uri = if clean_key.is_empty() {
            format!("/{}", uri_encode_path(&cfg.bucket))
        } else {
            format!(
                "/{}/{}",
                uri_encode_path(&cfg.bucket),
                uri_encode_path(clean_key)
            )
        };
        let full_url = format!("{}://{}{}", base.scheme(), host, canonical_uri);
        Ok((full_url, host, canonical_uri))
    } else {
        let host = format!("{}.{}{}", cfg.bucket, host_only, port_suffix);
        let canonical_uri = format!("/{}", uri_encode_path(clean_key));
        let full_url = format!("{}://{}{}", base.scheme(), host, canonical_uri);
        Ok((full_url, host, canonical_uri))
    }
}

fn sign_v4(
    cfg: &S3Config,
    method: &str,
    host: &str,
    canonical_uri: &str,
    payload_hash: &str,
    amz_date: &str,
    date_stamp: &str,
) -> String {
    let canonical_headers =
        format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{}/s3/aws4_request", cfg.region);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );
    let k_secret = format!("AWS4{}", cfg.secret_key);
    let k_date = hmac_sha256(k_secret.as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, cfg.region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex_encode(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}",
        cfg.access_key
    )
}

#[allow(deprecated)]
fn ensure_tls_provider() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

impl S3Store {
    pub fn new(cfg: S3Config) -> Result<Self, StoreError> {
        ensure_tls_provider();
        let client = Client::builder()
            .build()
            .map_err(|e| StoreError::Internal(format!("初始化 S3 HTTP 客户端失败: {e}")))?;
        Ok(Self { client, cfg })
    }

    pub async fn ensure_bucket(&self) -> Result<(), StoreError> {
        let (url, host, uri) = build_object_url(&self.cfg, "")?;
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let payload_hash = sha256_hex(&[]);
        let auth = sign_v4(
            &self.cfg,
            "PUT",
            &host,
            &uri,
            &payload_hash,
            &amz_date,
            &date_stamp,
        );
        let resp = self
            .client
            .put(&url)
            .header("Host", &host)
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Authorization", auth)
            .send()
            .await
            .map_err(|e| StoreError::Internal(format!("检查或创建 S3 存储桶失败: {e}")))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) || status == 409 {
            return Ok(());
        }
        let body = resp.text().await.unwrap_or_default();
        Err(StoreError::Internal(format!(
            "创建 S3 存储桶返回 {status}: {body}"
        )))
    }

    pub async fn put_blob(&self, key: &str, data: Bytes) -> Result<(), StoreError> {
        let (url, host, uri) = build_object_url(&self.cfg, key)?;
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let data_for_hash = data.clone();
        let payload_hash = tokio::task::spawn_blocking(move || sha256_hex(&data_for_hash))
            .await
            .map_err(|e| StoreError::Internal(format!("计算 S3 对象哈希失败: {e}")))?;
        let auth = sign_v4(
            &self.cfg,
            "PUT",
            &host,
            &uri,
            &payload_hash,
            &amz_date,
            &date_stamp,
        );
        let resp = self
            .client
            .put(&url)
            .header("Host", &host)
            .header("Content-Type", "application/octet-stream")
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Authorization", auth)
            .body(data)
            .send()
            .await
            .map_err(|e| StoreError::Internal(format!("上传对象到 S3 失败: {e}")))?;
        if !resp.status().is_success() {
            let code = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(StoreError::Internal(format!(
                "上传对象到 S3 返回 {code}: {text}"
            )));
        }
        Ok(())
    }

    pub async fn get_blob(&self, key: &str) -> Result<Option<Bytes>, StoreError> {
        let (url, host, uri) = build_object_url(&self.cfg, key)?;
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let payload_hash = sha256_hex(&[]);
        let auth = sign_v4(
            &self.cfg,
            "GET",
            &host,
            &uri,
            &payload_hash,
            &amz_date,
            &date_stamp,
        );
        let resp = self
            .client
            .get(&url)
            .header("Host", &host)
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Authorization", auth)
            .send()
            .await
            .map_err(|e| StoreError::Internal(format!("从 S3 下载对象失败: {e}")))?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            let code = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(StoreError::Internal(format!(
                "从 S3 下载对象返回 {code}: {text}"
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| StoreError::Internal(format!("读取 S3 对象内容失败: {e}")))?;
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_path_style_and_virtual_hosted_urls() {
        let path_cfg = S3Config {
            endpoint: "http://minio:9000".into(),
            bucket: "rtcloud".into(),
            region: "us-east-1".into(),
            access_key: "ak".into(),
            secret_key: "sk".into(),
            path_style: true,
        };
        let (u1, h1, p1) = build_object_url(&path_cfg, "blocks/a.rtblk").unwrap();
        assert_eq!(u1, "http://minio:9000/rtcloud/blocks/a.rtblk");
        assert_eq!(h1, "minio:9000");
        assert_eq!(p1, "/rtcloud/blocks/a.rtblk");

        let vh_cfg = S3Config {
            endpoint: "https://oss-cn-hangzhou.aliyuncs.com".into(),
            bucket: "my-bucket".into(),
            region: "cn-hangzhou".into(),
            access_key: "ak".into(),
            secret_key: "sk".into(),
            path_style: false,
        };
        let (u2, h2, p2) = build_object_url(&vh_cfg, "blobs/abc").unwrap();
        assert_eq!(
            u2,
            "https://my-bucket.oss-cn-hangzhou.aliyuncs.com/blobs/abc"
        );
        assert_eq!(h2, "my-bucket.oss-cn-hangzhou.aliyuncs.com");
        assert_eq!(p2, "/blobs/abc");
    }

    #[test]
    fn generates_deterministic_sigv4_header() {
        let cfg = S3Config {
            endpoint: "http://minio:9000".into(),
            bucket: "rtcloud".into(),
            region: "us-east-1".into(),
            access_key: "AKIAEXAMPLE".into(),
            secret_key: "SECRETEXAMPLE".into(),
            path_style: true,
        };
        let auth = sign_v4(
            &cfg,
            "GET",
            "minio:9000",
            "/rtcloud/blobs/deadbeef",
            &sha256_hex(&[]),
            "20261223T150000Z",
            "20261223",
        );
        assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261223/us-east-1/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature="));
        assert_eq!(auth.rsplit("Signature=").next().unwrap().len(), 64);
    }
}
