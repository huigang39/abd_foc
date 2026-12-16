//! The digest includes the manifest, schema and the ordered *contents* of every
//! source file. A BTreeSet fixes the order even if the directory listing changes.
use super::*;


impl Library {
    pub(super) fn fingerprint(
        &self,
        manifest: &[u8],
        paths: BTreeSet<String>,
    ) -> Result<String, String> {
        let mut digest = Sha256::new();
        digest.update(manifest);
        let schema =
            serde_json::to_vec(crate::configuration::catalog()).map_err(|e| e.to_string())?;
        digest.update(schema);

        for name in paths {
            let path = self.path(&name)?;
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            digest.update(name.as_bytes());
            digest.update([0]);
            digest.update(bytes);
            digest.update([0]);
        }
        Ok(format!("{:x}", digest.finalize()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fingerprint_preserves_sorted_byte_stream_and_reports_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library {
            root: dir.path().canonicalize().unwrap(),
            manifest: Value::Null,
            identity: Value::Null,
        };
        let mut paths = BTreeSet::new();
        for i in (0..12).rev() {
            let name = format!("file-{i}.c");
            std::fs::write(dir.path().join(&name), vec![i; i as usize]).unwrap();
            paths.insert(name);
        }
        let mut expected = Sha256::new();
        expected.update(b"manifest");
        expected.update(serde_json::to_vec(crate::configuration::catalog()).unwrap());
        for path in &paths {
            expected.update(path.as_bytes());
            expected.update([0]);
            expected.update(std::fs::read(dir.path().join(path)).unwrap());
            expected.update([0]);
        }
        let actual = library.fingerprint(b"manifest", paths.clone()).unwrap();
        assert_eq!(actual, format!("{:x}", expected.finalize()));
        std::fs::remove_file(dir.path().join("file-9.c")).unwrap();
        assert!(
            library
                .fingerprint(b"manifest", paths)
                .unwrap_err()
                .contains("file-9.c")
        );
    }
}
