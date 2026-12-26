use super::*;
fn setup() -> (tempfile::TempDir, Store, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let key = home.join("private.key");
    create_key(&key).unwrap();
    assert!(create_key(&key).is_err());
    let app = home.join("install");
    fs::create_dir_all(app.join("catalog")).unwrap();
    for name in [
        "rtstudio.exe",
        "rtcode.exe",
        "rtlink.exe",
        "rtscope.exe",
        "catalog/project_options.json",
        "catalog/ui.json",
        "catalog/components.json",
    ] {
        fs::write(app.join(name), name.as_bytes()).unwrap();
    }
    let repository = "example/ABD-FOC-Releases";
    publish(&app, &home.join("base"), repository, "0.2.0", &key).unwrap();
    let store = Store::load(app.clone(), &home.join("local")).unwrap();
    let next = home.join("next");
    let input = home.join("copy");
    fs::create_dir(&input).unwrap();
    let copy = home.join("base").join("ABD-FOC-0.2.0-windows-x64.zip");
    zip::ZipArchive::new(fs::File::open(copy).unwrap())
        .unwrap()
        .extract(&input)
        .unwrap();
    fs::write(input.join("rtstudio.exe"), b"version two").unwrap();
    publish(&input, &next, repository, "0.2.1-rc.1", &key).unwrap();
    (
        tmp,
        store,
        next.join(FEED),
        next.join("ABD-FOC-0.2.1-rc.1-windows-x64.zip"),
    )
}
#[test]
fn signed_channel_requires_matching_repository() {
    let (tmp, mut store, _, _) = setup();
    let out = tmp.path().join("other");
    let dir = tmp.path().join("payload");
    fs::create_dir(&dir).unwrap();
    zip::ZipArchive::new(
        fs::File::open(tmp.path().join("base/ABD-FOC-0.2.0-windows-x64.zip")).unwrap(),
    )
    .unwrap()
    .extract(&dir)
    .unwrap();
    let repo = "huigang39/ABD-FOC-Releases";
    publish(&dir, &out, repo, "0.2.2", &tmp.path().join("private.key")).unwrap();
    let bytes = fs::read(out.join(FEED)).unwrap();
    assert!(store.decode_release(&bytes).is_err());
    store.root.repository = repo.to_string();
    assert_eq!(store.repository(), repo);
    assert_eq!(
        store.decode_release(&bytes).unwrap().version.to_string(),
        "0.2.2"
    );
}

#[test]
fn signed_archive_name_must_match_release_version() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use ring::signature::Ed25519KeyPair;

    let (tmp, store, feed, _) = setup();
    let data = fs::read(&feed).unwrap();
    let release = store.decode_release(&data).unwrap();
    assert_eq!(release.archive_name(), "ABD-FOC-0.2.1-rc.1-windows-x64.zip");
    let signed: serde_json::Value = serde_json::from_slice(&data).unwrap();
    let mut body: serde_json::Value =
        serde_json::from_slice(&STANDARD.decode(signed["body"].as_str().unwrap()).unwrap())
            .unwrap();
    let key =
        Ed25519KeyPair::from_pkcs8(&fs::read(tmp.path().join("private.key")).unwrap()).unwrap();
    let sign = |value: &serde_json::Value| {
        let raw = serde_json::to_vec(value).unwrap();
        serde_json::to_vec(&serde_json::json!({
            "body": STANDARD.encode(&raw),
            "signature": STANDARD.encode(key.sign(&raw).as_ref())
        }))
        .unwrap()
    };
    for bad in [
        "../elsewhere.zip",
        "ABD-FOC-0.2.2-windows-x64.zip",
        "RTStudio-0.2.1-rc.1-windows-x64.zip",
        "https://example.org/other.zip",
    ] {
        body["archive"] = bad.into();
        assert!(store.decode_release(&sign(&body)).is_err());
    }
    body.as_object_mut().unwrap().remove("archive");
    assert!(store.decode_release(&sign(&body)).is_err());
}

#[test]
fn launch_rollback_and_return_with_the_same_signed_payload() {
    let (_tmp, s, feed, _) = setup();
    let current = s.root.version.clone();
    let next = s.import(&feed).unwrap();
    assert_eq!(s.select(false).unwrap(), current);
    assert_eq!(s.select(true).unwrap(), next);
    assert_eq!(s.verified(&next).unwrap(), s.home.join(next.to_string()));
    assert!(s.status().unwrap().trial);
    s.accept(&next).unwrap();
    s.rollback().unwrap();
    assert!(s.status().unwrap().paused);
    assert_eq!(s.select(true).unwrap(), current);
    s.rollback().unwrap();
    assert_eq!(s.select(true).unwrap(), next);
    s.accept(&next).unwrap();
    assert_eq!(s.status().unwrap().active, next);
    assert_eq!(s.status().unwrap().previous.unwrap(), current);
}
#[test]
fn failed_start_recovers_the_previous_version_and_pauses() {
    let (_tmp, s, feed, _) = setup();
    let v = s.import(&feed).unwrap();
    assert_eq!(s.select(true).unwrap(), v);
    assert_eq!(s.select(true).unwrap(), s.root.version);
    assert!(s.status().unwrap().paused);
    assert!(s.status().unwrap().pending.is_none());
}
#[test]
fn reject_forged_feeds_changed_archive_and_unsafe_paths() {
    let (tmp, s, feed, zip) = setup();
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&feed).unwrap()).unwrap();
    v["signature"] = "AA==".into();
    assert!(s.decode_release(&serde_json::to_vec(&v).unwrap()).is_err());
    let mut f = s.clone();
    let other = tmp.path().join("second");
    create_key(&other).unwrap();
    f.root.public_key = public_key(&other).unwrap();
    assert!(f.import(&feed).is_err());
    let mut bytes = fs::read(&zip).unwrap();
    bytes[8] ^= 1;
    fs::write(&zip, bytes).unwrap();
    assert!(s.import(&feed).is_err());
    assert!(s.status().unwrap().pending.is_none());
    for name in [
        "../rtstudio.exe",
        "catalog/../a.json",
        "C:/evil",
        "catalog/NUL.json",
        "licenses/a:b",
        "slave/library.json",
        "projects/secret.json",
    ] {
        assert!(!package::valid_name(name));
    }
}
#[test]
fn choose_a_cached_version_beyond_the_previous_pair_without_network() {
    let (tmp, s, feed, _) = setup();
    let first = s.root.version.clone();
    let second = s.import(&feed).unwrap();
    s.select(true).unwrap();
    s.accept(&second).unwrap();
    let out = tmp.path().join("latest");
    publish(
        &tmp.path().join("copy"),
        &out,
        s.repository(),
        "0.2.3",
        &tmp.path().join("private.key"),
    )
    .unwrap();
    let last = s.import(&out.join(FEED)).unwrap();
    s.select(true).unwrap();
    s.accept(&last).unwrap();
    assert_eq!(s.local_versions().len(), 3);
    assert_eq!(s.status().unwrap().previous.unwrap(), second);
    s.stage_tag("v0.2.0").unwrap();
    assert_eq!(s.status().unwrap().pending, Some(first.clone()));
    assert!(s.status().unwrap().paused);
    assert_eq!(s.select(true).unwrap(), first);
    s.stage_tag("0.2.1-rc.1").unwrap();
    assert_eq!(s.status().unwrap().pending, Some(second.clone()));
    fs::write(s.verified(&last).unwrap().join("rtlink.exe"), b"modified").unwrap();
    assert!(s.stage_tag("0.2.3").is_err());
    assert_eq!(s.status().unwrap().pending, Some(second));
}

#[test]
fn extracted_tampering_is_detected_before_launch() {
    let (_tmp, s, feed, _) = setup();
    let v = s.import(&feed).unwrap();
    fs::write(s.verified(&v).unwrap().join("rtlink.exe"), b"oops").unwrap();
    assert!(s.verified(&v).is_err());
    s.cancel().unwrap();
    assert_eq!(s.select(true).unwrap(), s.root.version);
}

#[test]
fn actual_transfer_progress_and_cleanup_after_errors() {
    let (tmp, s, feed, zip) = setup();
    let observer = s.clone();
    assert!(s.progress().is_none());
    {
        let _running = s.tracker.start(None);
        assert_eq!(observer.progress().unwrap().phase, Phase::Manifest);
        let file = tmp.path().join("partial.zip");
        s.tracker.download(&file, 8);
        for n in [0, 2, 6, 8] {
            if n > 0 {
                fs::write(&file, vec![0; n]).unwrap();
            }
            assert_eq!(
                observer.progress().unwrap().phase,
                Phase::Download {
                    received: n as u64,
                    total: 8
                }
            );
        }
        s.tracker.phase(Phase::VerifyArchive);
        assert_eq!(observer.progress().unwrap().phase, Phase::VerifyArchive);
    }
    assert!(observer.progress().is_none());
    fs::write(zip, b"bad").unwrap();
    assert!(s.import(&feed).is_err());
    assert!(observer.progress().is_none());
    assert!(s.status().unwrap().pending.is_none());
}

#[test]
fn remote_switch_reuses_only_matching_verified_files() {
    let (tmp, s, feed, zip) = setup();
    let data = fs::read(&feed).unwrap();
    let doc = s.decode_release(&data).unwrap();
    let v = s.import(&feed).unwrap();
    s.cancel().unwrap();
    fs::remove_file(zip).unwrap();
    assert!(s.stage_remote(&data, &doc, tmp.path(), true).is_err());
    assert!(s.status().unwrap().pending.is_none());
    s.pause(false).unwrap();
    assert_eq!(s.stage_remote(&data, &doc, tmp.path(), true).unwrap(), v);
    assert_eq!(s.status().unwrap().pending, Some(v.clone()));
    s.cancel().unwrap();
    let cache = s.home.join(v.to_string());
    fs::write(cache.join(FEED), b"other").unwrap();
    assert!(
        s.stage_remote(&data, &doc, tmp.path(), false)
            .unwrap_err()
            .contains("不一致")
    );
    fs::write(cache.join(FEED), &data).unwrap();
    fs::write(cache.join("rtcode.exe"), b"tampered").unwrap();
    assert!(
        s.stage_remote(&data, &doc, tmp.path(), false)
            .unwrap_err()
            .contains("校验")
    );
    assert!(s.stage_tag(&v.to_string()).is_err());
    assert!(s.progress().is_none());
    assert!(s.status().unwrap().pending.is_none());
}

#[test]
fn bundled_project_json_passes_release_pack_and_verify_without_licenses() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let key = home.join("private.key");
    create_key(&key).unwrap();
    let app = home.join("install");
    fs::create_dir_all(app.join("catalog/projects/NEO_75H_LD")).unwrap();
    for name in [
        "rtstudio.exe",
        "rtcode.exe",
        "rtlink.exe",
        "rtscope.exe",
        "catalog/project_options.json",
        "catalog/ui.json",
        "catalog/projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
    ] {
        fs::write(app.join(name), name.as_bytes()).unwrap();
    }
    let repo = "example/ABD-FOC-Releases";
    publish(&app, &home.join("base"), repo, "0.0.1", &key).unwrap();
    let store = Store::load(app.clone(), &home.join("local")).unwrap();
    let next_in = home.join("next_in");
    fs::create_dir_all(next_in.join("catalog/projects/NEO_75H_LD")).unwrap();
    for name in [
        "rtstudio.exe",
        "rtcode.exe",
        "rtlink.exe",
        "rtscope.exe",
        "catalog/project_options.json",
        "catalog/ui.json",
        "catalog/projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
    ] {
        fs::write(next_in.join(name), format!("v2:{name}")).unwrap();
    }
    let next_out = home.join("next_out");
    publish(&next_in, &next_out, repo, "0.0.2", &key).unwrap();
    let v2 = store.import(&next_out.join(FEED)).unwrap();
    let unpacked = store.verified(&v2).unwrap();
    assert!(
        unpacked
            .join("catalog/projects/NEO_75H_LD/NEO_75H_LD.rtcode.json")
            .is_file()
    );
    assert!(!unpacked.join("licenses").exists());
    assert!(!unpacked.join("THIRD-PARTY-NOTICES.md").exists());
}
