use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::SystemTime,
};

struct Validation {
    root: PathBuf,
    manifest: Option<(SystemTime, u64)>,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct LibraryCheck(RefCell<Option<Validation>>);

impl LibraryCheck {
    pub(super) fn clear(&mut self) {
        self.0.get_mut().take();
    }

    pub(super) fn error(&self, root: &Path) -> Option<String> {
        let manifest = root
            .join("library.json")
            .metadata()
            .ok()
            .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        let mut cache = self.0.borrow_mut();
        if let Some(saved) = cache.as_ref()
            && saved.root == root
            && saved.manifest == manifest
        {
            return saved.error.clone();
        }
        let error = crate::generator::foc::library_identity(root).err();
        *cache = Some(Validation {
            root: root.to_owned(),
            manifest,
            error: error.clone(),
        });
        error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_presence_does_not_imply_a_valid_source_library() {
        let root = tempfile::tempdir().unwrap();
        let mut check = LibraryCheck::default();
        let path = root.path().join("library.json");
        std::fs::write(&path, "{}").unwrap();
        let first = check.error(root.path()).unwrap();
        std::fs::write(&path, "{").unwrap();
        assert_ne!(first, check.error(root.path()).unwrap());
        check.clear();
        assert!(check.0.borrow().is_none());
        let valid = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase");
        assert_eq!(check.error(&valid), None);
        assert!(check.error(root.path()).is_some());
    }
}
