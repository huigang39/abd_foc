use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

fn parse_depfile(dep_path: &Path, root: &Path) -> Option<Vec<PathBuf>> {
    let raw = std::fs::read_to_string(dep_path).ok()?;
    parse_depfile_raw(&raw, root)
}

fn parse_depfile_raw(raw: &str, root: &Path) -> Option<Vec<PathBuf>> {
    let joined = raw.replace("\\\r\n", " ").replace("\\\n", " ");
    let first = joined.lines().find(|s| !s.trim().is_empty())?;
    let start = first
        .match_indices(':')
        .find(|(i, _)| {
            first
                .as_bytes()
                .get(i + 1)
                .is_some_and(u8::is_ascii_whitespace)
        })?
        .0;
    let mut result = Vec::new();
    let mut name = String::new();
    let mut chars = first[start + 1..].chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && matches!(chars.peek(), Some(' ' | '\t' | '#')) {
            name.push(chars.next()?);
        } else if ch == '$' && chars.peek() == Some(&'$') {
            chars.next();
            name.push('$');
        } else if ch.is_whitespace() {
            if !name.is_empty() {
                result.push(root.join(&name));
                name.clear();
            }
        } else {
            name.push(ch);
        }
    }
    if !name.is_empty() {
        result.push(root.join(name));
    }
    (!result.is_empty()).then_some(result)
}

type DigestSlot = Arc<OnceLock<Option<[u8; 32]>>>;

pub struct FileHashCache {
    root: PathBuf,
    entries: Mutex<HashMap<PathBuf, DigestSlot>>,
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    out
}

impl FileHashCache {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            entries: Mutex::default(),
            #[cfg(test)]
            reads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn hash(&self, path: &Path) -> Option<[u8; 32]> {
        let key = normalize_path(path);
        let slot = {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            match entries.get(&key) {
                Some(slot) => slot.clone(),
                None => entries.entry(key).or_default().clone(),
            }
        };
        *slot.get_or_init(|| {
            #[cfg(test)]
            self.reads
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(Sha256::digest(fs::read(path).ok()?).into())
        })
    }
}

pub fn invalidate(sig_path: &Path) -> Result<(), String> {
    match fs::remove_file(sig_path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("更新编译缓存失败 {}: {error}", sig_path.display())),
    }
}

pub fn dep_and_sig_paths(cache_dir: &Path, key: &str) -> (PathBuf, PathBuf) {
    (
        cache_dir.join(format!("{key}.d")),
        cache_dir.join(format!("{key}.sig")),
    )
}

fn compute_signature(
    cache: &FileHashCache,
    compiler_key: &str,
    args: &[String],
    source: &Path,
    extra_deps: &[PathBuf],
    dep_path: Option<&Path>,
) -> Option<String> {
    let mut hasher = Sha256::new();
    hasher.update(b"abd-inc-v1\0");
    hasher.update(compiler_key.as_bytes());
    hasher.update(b"\0");
    for arg in args {
        hasher.update(arg.as_bytes());
        hasher.update(b"\0");
    }
    hasher.update(cache.hash(source)?);
    hasher.update(b"\0");
    for extra in extra_deps {
        hasher.update(cache.hash(extra)?);
        hasher.update(b"\0");
    }
    if let Some(dep_file) = dep_path {
        let mut deps = parse_depfile(dep_file, &cache.root)?;
        deps.sort();
        deps.dedup();
        for dep in deps {
            hasher.update(cache.hash(&dep)?);
            hasher.update(b"\0");
        }
    }
    Some(format!("{:x}", hasher.finalize()))
}

#[allow(clippy::too_many_arguments)]
pub fn is_up_to_date(
    cache: &FileHashCache,
    object: &Path,
    dep_path: Option<&Path>,
    sig_path: &Path,
    compiler_key: &str,
    args: &[String],
    source: &Path,
    extra_deps: &[PathBuf],
) -> bool {
    if !object.is_file() {
        return false;
    }
    let Ok(saved) = fs::read_to_string(sig_path) else {
        return false;
    };
    let Some(expected) = compute_signature(cache, compiler_key, args, source, extra_deps, dep_path)
    else {
        return false;
    };
    saved.trim() == expected
}

pub fn save_signature(
    cache: &FileHashCache,
    dep_path: Option<&Path>,
    sig_path: &Path,
    compiler_key: &str,
    args: &[String],
    source: &Path,
    extra_deps: &[PathBuf],
) {
    if let Some(sig) = compute_signature(cache, compiler_key, args, source, extra_deps, dep_path) {
        if let Some(parent) = sig_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(sig_path, sig);
    }
}

fn compute_link_signature(
    cache: &FileHashCache,
    compiler_key: &str,
    link_args: &[String],
    linker_script: &Path,
    objects: &[PathBuf],
) -> Option<String> {
    let mut hasher = Sha256::new();
    hasher.update(b"abd-link-v1\0");
    hasher.update(compiler_key.as_bytes());
    hasher.update(b"\0");
    for arg in link_args {
        hasher.update(arg.as_bytes());
        hasher.update(b"\0");
    }
    hasher.update(cache.hash(linker_script)?);
    hasher.update(b"\0");
    for obj in objects {
        hasher.update(cache.hash(obj)?);
        hasher.update(b"\0");
    }
    Some(format!("{:x}", hasher.finalize()))
}

#[allow(clippy::too_many_arguments)]
pub fn is_link_up_to_date(
    cache: &FileHashCache,
    elf: &Path,
    bin: &Path,
    sig_path: &Path,
    compiler_key: &str,
    link_args: &[String],
    linker_script: &Path,
    objects: &[PathBuf],
) -> bool {
    if !elf.is_file() || (elf != bin && !bin.is_file()) {
        return false;
    }
    let Ok(saved) = fs::read_to_string(sig_path) else {
        return false;
    };
    let Some(expected) =
        compute_link_signature(cache, compiler_key, link_args, linker_script, objects)
    else {
        return false;
    };
    saved.trim() == expected
}

pub fn save_link_signature(
    cache: &FileHashCache,
    sig_path: &Path,
    compiler_key: &str,
    link_args: &[String],
    linker_script: &Path,
    objects: &[PathBuf],
) {
    if let Some(sig) =
        compute_link_signature(cache, compiler_key, link_args, linker_script, objects)
    {
        let _ = fs::write(sig_path, sig);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_units_read_each_common_header_once_per_build() {
        let root = tempfile::tempdir().unwrap();
        let shared = root.path().join("header.h");
        fs::write(&shared, b"old").unwrap();
        let cache = FileHashCache::new(root.path());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..50 {
                        assert!(cache.hash(&shared).is_some());
                    }
                });
            }
        });
        assert_eq!(cache.reads.load(std::sync::atomic::Ordering::Relaxed), 1);
        fs::write(&shared, b"new").unwrap();
        assert_ne!(
            cache.hash(&shared),
            FileHashCache::new(root.path()).hash(&shared)
        );
    }

    #[test]
    fn failed_recompile_cannot_reuse_an_earlier_signature() {
        let root = tempfile::tempdir().unwrap();
        let sig = root.path().join("sample.sig");
        let obj = root.path().join("sample.o");
        let src = root.path().join("sample.c");
        let dep = root.path().join("sample.d");
        let header = root.path().join("shared.h");
        fs::write(&src, b"source").unwrap();
        fs::write(&obj, b"object").unwrap();
        fs::write(&dep, b"sample.o: sample.c shared.h").unwrap();
        fs::write(&header, b"original").unwrap();
        save_signature(
            &FileHashCache::new(root.path()),
            Some(&dep),
            &sig,
            "cc",
            &[],
            &src,
            &[],
        );
        let valid = || {
            is_up_to_date(
                &FileHashCache::new(root.path()),
                &obj,
                Some(&dep),
                &sig,
                "cc",
                &[],
                &src,
                &[],
            )
        };
        assert!(valid());
        fs::write(&header, b"modified").unwrap();
        assert!(!valid());
        invalidate(&sig).unwrap();
        fs::write(&header, b"original").unwrap();
        assert!(!valid());
    }

    #[test]
    fn resolves_escaped_header_names_and_drops_phony_rules() {
        let base = Path::new("work");
        let deps = parse_depfile_raw(
            "C:/output/file.o: src/a.c \\\r\n inc/a\\ b.h inc/a\\#b.h inc/$$x.h\ninc/a\\ b.h:\n",
            base,
        )
        .unwrap();
        assert_eq!(
            deps,
            ["src/a.c", "inc/a b.h", "inc/a#b.h", "inc/$x.h"].map(|s| base.join(s))
        );
        assert!(parse_depfile_raw("missing target", base).is_none());
        assert!(parse_depfile_raw("foo: \n", base).is_none());
    }
}
