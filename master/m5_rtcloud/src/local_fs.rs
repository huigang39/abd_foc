use crate::store::StoreError;
use bytes::Bytes;
use std::path::{Component, Path, PathBuf};

pub struct LocalFsStore {
    root: PathBuf,
}

impl LocalFsStore {
    pub fn new(root: PathBuf) -> Result<Self, StoreError> {
        std::fs::create_dir_all(&root)
            .map_err(|e| StoreError::Internal(format!("创建对象存储目录失败: {e}")))?;
        Ok(Self { root })
    }

    fn resolve_key(&self, key: &str) -> Result<PathBuf, StoreError> {
        let rel = Path::new(key.trim_start_matches('/'));
        let mut out = self.root.clone();
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => out.push(part),
                _ => return Err(StoreError::BadRequest("无效的对象存储键路径".into())),
            }
        }
        Ok(out)
    }

    pub async fn put_blob(&self, key: &str, data: Bytes) -> Result<(), StoreError> {
        let path = self.resolve_key(key)?;
        let parent = path
            .parent()
            .ok_or_else(|| StoreError::BadRequest("无效的对象存储键路径".into()))?
            .to_path_buf();
        static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let nonce = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("obj");
        let tmp = parent.join(format!(".{base_name}.{}.{nonce:x}.tmp", std::process::id()));
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&parent)
                .map_err(|e| StoreError::Internal(format!("创建对象子目录失败: {e}")))?;
            if let Err(e) = std::fs::write(&tmp, &data) {
                let _ = std::fs::remove_file(&tmp);
                return Err(StoreError::Internal(format!("写入临时对象文件失败: {e}")));
            }
            if let Err(e) = std::fs::rename(&tmp, &path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(StoreError::Internal(format!("落盘对象文件失败: {e}")));
            }
            Ok(())
        })
        .await
        .map_err(|e| StoreError::Internal(format!("对象存储写入线程异常: {e}")))?
    }

    pub async fn get_blob(&self, key: &str) -> Result<Option<Bytes>, StoreError> {
        let path = self.resolve_key(key)?;
        tokio::task::spawn_blocking(move || match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(Bytes::from(bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(StoreError::Internal(format!("读取对象文件失败: {e}"))),
        })
        .await
        .map_err(|e| StoreError::Internal(format!("对象存储读取线程异常: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn puts_reads_overwrites_and_returns_none_for_missing() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFsStore::new(dir.path().join("objects")).unwrap();
        assert_eq!(store.get_blob("blobs/missing").await.unwrap(), None);

        store
            .put_blob("blobs/abc", Bytes::from_static(b"hello"))
            .await
            .unwrap();
        assert_eq!(
            store.get_blob("blobs/abc").await.unwrap(),
            Some(Bytes::from_static(b"hello"))
        );

        store
            .put_blob("blobs/abc", Bytes::from_static(b"world!"))
            .await
            .unwrap();
        assert_eq!(
            store.get_blob("blobs/abc").await.unwrap(),
            Some(Bytes::from_static(b"world!"))
        );
    }

    #[tokio::test]
    async fn rejects_path_traversal_keys() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFsStore::new(dir.path().join("objects")).unwrap();
        assert!(matches!(
            store
                .put_blob("../escape.bin", Bytes::from_static(b"bad"))
                .await,
            Err(StoreError::BadRequest(_))
        ));
        assert!(matches!(
            store.get_blob("blobs/../../secret").await,
            Err(StoreError::BadRequest(_))
        ));
    }
}
