use crate::compiler::sha256;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Default)]
pub(crate) struct FileHashCache {
    entries: Mutex<HashMap<PathBuf, String>>,
}

impl FileHashCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn hash(&self, path: &Path) -> Option<String> {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(existing) = self.entries.lock().unwrap().get(&key).cloned() {
            return Some(existing);
        }
        let bytes = fs::read(&key).ok()?;
        let digest = sha256(&bytes);
        self.entries.lock().unwrap().insert(key, digest.clone());
        Some(digest)
    }
}

pub(crate) fn parallel_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(4, 8))
        .unwrap_or(4)
}

pub(crate) fn dep_and_sig_paths(cache_dir: &Path, key: &str) -> (PathBuf, PathBuf) {
    (
        cache_dir.join(format!("{key}.d")),
        cache_dir.join(format!("{key}.sig")),
    )
}

fn parse_depfile(dep_path: &Path) -> Option<Vec<PathBuf>> {
    let raw = fs::read_to_string(dep_path).ok()?;
    let joined = raw.replace("\\\r\n", " ").replace("\\\n", " ");
    let bytes = joined.as_bytes();
    let mut colon_pos = None;
    for i in 0..bytes.len() {
        if bytes[i] == b':' {
            let next = bytes.get(i + 1).copied();
            if next.is_none_or(|b| b.is_ascii_whitespace()) {
                colon_pos = Some(i);
                break;
            }
        }
    }
    let rest = &joined[colon_pos? + 1..];
    let mut paths = Vec::new();
    let mut current = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek()
                && (next == ' ' || next == '#')
            {
                current.push(chars.next().unwrap());
                continue;
            }
            current.push(ch);
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                paths.push(PathBuf::from(std::mem::take(&mut current)));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        paths.push(PathBuf::from(current));
    }
    if paths.is_empty() {
        None
    } else {
        Some(paths)
    }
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
    hasher.update(cache.hash(source)?.as_bytes());
    hasher.update(b"\0");
    for extra in extra_deps {
        hasher.update(cache.hash(extra)?.as_bytes());
        hasher.update(b"\0");
    }
    if let Some(dep_file) = dep_path {
        let mut deps = parse_depfile(dep_file)?;
        deps.sort();
        deps.dedup();
        for dep in deps {
            hasher.update(cache.hash(&dep)?.as_bytes());
            hasher.update(b"\0");
        }
    }
    Some(format!("{:x}", hasher.finalize()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn is_up_to_date(
    cache: &FileHashCache,
    object: &Path,
    dep_path: Option<&Path>,
    sig_path: &Path,
    compiler_key: &str,
    args: &[String],
    source: &Path,
    extra_deps: &[PathBuf],
) -> bool {
    if !object.is_file() || !sig_path.is_file() {
        return false;
    }
    if let Some(dep_file) = dep_path
        && !dep_file.is_file()
    {
        return false;
    }
    let Ok(saved) = fs::read_to_string(sig_path) else {
        return false;
    };
    let Some(expected) =
        compute_signature(cache, compiler_key, args, source, extra_deps, dep_path)
    else {
        return false;
    };
    saved.trim() == expected
}

pub(crate) fn save_signature(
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
    hasher.update(cache.hash(linker_script)?.as_bytes());
    hasher.update(b"\0");
    for obj in objects {
        hasher.update(cache.hash(obj)?.as_bytes());
        hasher.update(b"\0");
    }
    Some(format!("{:x}", hasher.finalize()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn is_link_up_to_date(
    cache: &FileHashCache,
    elf: &Path,
    bin: &Path,
    sig_path: &Path,
    compiler_key: &str,
    link_args: &[String],
    linker_script: &Path,
    objects: &[PathBuf],
) -> bool {
    if !elf.is_file() || !bin.is_file() || !sig_path.is_file() {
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

pub(crate) fn save_link_signature(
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
