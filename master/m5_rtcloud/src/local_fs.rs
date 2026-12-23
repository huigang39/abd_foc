use crate::store::StoreError;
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

    pub async fn put_object(&self, key: &str, data: &[u8]) -> Result<(), StoreError> {
        let path = self.resolve_key(key)?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| StoreError::Internal(format!("创建对象子目录失败: {e}")))?;
        }
        let tmp = path.with_extension("tmp");
        tokio::fs::write(&tmp, data)
            .await
            .map_err(|e| StoreError::Internal(format!("写入临时对象文件失败: {e}")))?;
        tokio::fs::rename(&tmp, &path)
            .await
            .map_err(|e| StoreError::Internal(format!("落盘对象文件失败: {e}")))?;
        Ok(())
    }

    pub async fn get_object(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let path = self.resolve_key(key)?;
        match tokio::fs::read(&path).await {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(StoreError::Internal(format!("读取对象文件失败: {e}"))),
        }
    }
}
