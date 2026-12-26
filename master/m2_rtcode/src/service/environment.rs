use std::path::Path;

#[derive(Default)]
pub(super) struct LibraryCheck;

impl LibraryCheck {
    pub(super) fn clear(&mut self) {
        crate::generator::foc_library::Library::clear_cache();
    }

    pub(super) fn error(&self, root: &Path) -> Option<String> {
        match crate::generator::foc_library::Library::open(root) {
            Ok(lib) => lib.verify_files_exist().err(),
            Err(err) => Some(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_presence_does_not_imply_a_valid_source_library() {
        let root = tempfile::tempdir().unwrap();
        let mut check = LibraryCheck;
        let path = root.path().join("library.json");
        std::fs::write(&path, "{}").unwrap();
        let first = check.error(root.path()).unwrap();
        std::fs::write(&path, "{").unwrap();
        assert_ne!(first, check.error(root.path()).unwrap());
        check.clear();
        let valid = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../slave");
        assert_eq!(check.error(&valid), None);
        assert!(check.error(root.path()).is_some());
    }

    #[test]
    fn deleting_referenced_source_file_invalidates_cached_library_check() {
        let dir = tempfile::tempdir().unwrap();
        let src_dir = dir.path().join("s1_boot");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src_file = src_dir.join("boot_hash.c");
        std::fs::write(&src_file, "int boot_hash(void) { return 0; }\n").unwrap();
        let manifest = serde_json::json!({
            "id": "abd-foc",
            "version": "1.0.0",
            "files": [{
                "moduleId": "bootloader",
                "layer": "boot",
                "feature": "bootloader",
                "path": "s1_boot/boot_hash.c"
            }],
            "composition": {}
        });
        std::fs::write(dir.path().join("library.json"), manifest.to_string()).unwrap();
        let check = LibraryCheck;
        assert_eq!(check.error(dir.path()), None);
        std::fs::remove_file(&src_file).unwrap();
        assert!(check.error(dir.path()).is_some());
    }
}
