use super::*;
use std::fs;

fn pair(root: &Path, name: &str) -> PathBuf {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    let mut binary = [0u8; 72];
    binary[..2].copy_from_slice(b"MZ");
    binary[60] = 64;
    binary[64..68].copy_from_slice(b"PE\0\0");
    let arch: u16 = if cfg!(target_arch = "x86") {
        0x14c
    } else if cfg!(target_arch = "aarch64") {
        0xaa64
    } else {
        0x8664
    };
    binary[68..70].copy_from_slice(&arch.to_le_bytes());
    fs::write(dir.join(library_names()[0]), binary).unwrap();
    fs::write(
        dir.join(if cfg!(windows) {
            "JLink.exe"
        } else {
            "JLinkExe"
        }),
        binary,
    )
    .unwrap();
    dir
}

#[test]
fn newest_complete_suite_wins_over_path_order_and_bundled_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let old = pair(tmp.path(), "JLink_V798a");
    let recent = pair(tmp.path(), "JLink_V986a");
    let next = pair(tmp.path(), "JLink_V1001b");
    for dirs in [[old.clone(), recent.clone()], [recent.clone(), old.clone()]] {
        let item = select(None, dirs);
        assert_eq!(item.version.map(version_label).as_deref(), Some("9.86a"));
        assert!(item.executable.unwrap().starts_with(&recent));
        assert!(item.library.unwrap().starts_with(&recent));
    }
    let item = select(None, [next.clone(), recent.clone()]);
    assert_eq!(item.version.map(version_label).as_deref(), Some("10.01b"));
    fs::remove_file(next.join(library_names()[0])).unwrap();
    let item = select(None, [next, recent.clone()]);
    assert!(item.executable.unwrap().starts_with(&recent));
    assert!(item.library.unwrap().starts_with(&recent));
}

#[test]
fn explicit_installation_pins_both_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let old = pair(tmp.path(), "JLink_V798a");
    let recent = pair(tmp.path(), "JLink_V986a");
    let item = select(Some(&old), [recent]);
    assert_eq!(item.version, Some([7, 98, 1, 0]));
    let pinned = old.canonicalize().unwrap();
    assert!(item.library.unwrap().starts_with(&pinned));
    assert!(item.executable.unwrap().starts_with(&pinned));
}

#[cfg(windows)]
#[test]
fn skip_bad_pe_without_loading_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = pair(tmp.path(), "JLink_V986a");
    let file = dir.join(library_names()[0]);
    assert!(windows::compatible(&file));
    fs::write(&file, b"not a library").unwrap();
    assert!(!windows::compatible(&file));
}
