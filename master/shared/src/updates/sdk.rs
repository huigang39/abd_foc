use std::{collections::BTreeMap, fs, io::Read, path::Path};

fn stm32_version(text: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(text).ok()?;
    let pack = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("PackDescription"))?;
    ["Patch", "Release"].into_iter().find_map(|field| {
        let version = pack.attribute(field)?.trim().strip_prefix("FW.H7.")?;
        semver::Version::parse(version).ok().map(|v| v.to_string())
    })
}

fn hpm_version(text: &str) -> Option<String> {
    let fields = text
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            Some((key.trim(), value.trim()))
        })
        .collect::<BTreeMap<_, _>>();
    let number = |key: &str| fields.get(key)?.parse::<u32>().ok();
    let mut version = format!(
        "{}.{}.{}",
        number("VERSION_MAJOR")?,
        number("VERSION_MINOR")?,
        number("PATCHLEVEL")?
    );
    if fields.contains_key("VERSION_TWEAK") {
        let tweak = number("VERSION_TWEAK")?;
        if tweak != 0 {
            version.push_str(&format!(".{tweak}"));
        }
    }
    if let Some(&extra) = fields.get("EXTRAVERSION")
        && !matches!(extra, "" | "0")
    {
        if !extra.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        version.push('-');
        version.push_str(extra);
    }
    Some(version)
}

fn psc3_version(text: &str) -> Option<String> {
    let doc: serde_json::Value = serde_json::from_str(text).ok()?;
    let version = doc["source"]
        .as_str()?
        .strip_prefix("Burnon PSOC C3_iGaN_FourierMotor_V")?;
    version
        .split('.')
        .all(|n| n.parse::<u32>().is_ok())
        .then(|| format!("BSP V{version}"))
}

fn metadata(path: &Path, name: &str) -> Option<String> {
    const LIMIT: u64 = 256 * 1024;
    let mut bytes = Vec::new();
    let mut read = |input: &mut dyn Read| input.take(LIMIT + 1).read_to_end(&mut bytes).ok();
    let size = if path.is_dir() {
        let file = path.join(name);
        if !file.is_file() {
            return None;
        }
        read(&mut fs::File::open(file).ok()?)?
    } else {
        let mut archive = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
        read(&mut archive.by_name(name).ok()?)?
    };
    (size as u64 <= LIMIT).then(|| {
        String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .to_owned()
    })
}

pub fn sdk_version(component: &str, path: &Path) -> Option<String> {
    match component {
        "stm32h7" => stm32_version(&metadata(path, "package.xml")?),
        "hpm5e" => hpm_version(&metadata(path, "VERSION")?),
        "psc3" => psc3_version(&metadata(path, "manifest.json")?),
        _ => None,
    }
    .filter(|v| v.len() <= 64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn cube_prefers_patch_and_ignores_release_note_paths() {
        let patched = r#"<Package><PackDescription Release="FW.H7.1.13.0" Patch="FW.H7.1.13.1"><Note Patch="ReleaseNotes.html"/></PackDescription></Package>"#;
        assert_eq!(stm32_version(patched).as_deref(), Some("1.13.1"));
        let base = r#"<Package><PackDescription Release="FW.H7.1.14.0"/></Package>"#;
        assert_eq!(stm32_version(base).as_deref(), Some("1.14.0"));
        assert_eq!(stm32_version(&base.replace("FW.H7", "FW.F4")), None);
    }

    #[test]
    fn hpm_reads_numeric_fields_and_optional_suffixes() {
        let base = "VERSION_MAJOR = 1\r\nVERSION_MINOR = 13\r\nPATCHLEVEL = 0\r\n";
        let version = |extra: &str| hpm_version(&format!("{base}{extra}"));
        assert_eq!(
            version("VERSION_TWEAK=0\nEXTRAVERSION=0").as_deref(),
            Some("1.13.0")
        );
        assert_eq!(
            version("VERSION_TWEAK=2\nEXTRAVERSION=rc1").as_deref(),
            Some("1.13.0.2-rc1")
        );
        assert_eq!(version("EXTRAVERSION=../bad"), None);
        assert_eq!(hpm_version("VERSION_MAJOR=1"), None);
    }

    #[test]
    fn installed_directory_and_release_archive_agree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let path = root.join("sdk.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, data) in [
            ("VERSION", "VERSION_MAJOR=2\nVERSION_MINOR=0\nPATCHLEVEL=3"),
            (
                "package.xml",
                r#"<Package><PackDescription Release="FW.H7.1.12.0"/></Package>"#,
            ),
            (
                "manifest.json",
                r#"{"source":"Burnon PSOC C3_iGaN_FourierMotor_V1.03"}"#,
            ),
        ] {
            fs::write(root.join(name), data).unwrap();
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        for (id, expected) in [
            ("hpm5e", "2.0.3"),
            ("stm32h7", "1.12.0"),
            ("psc3", "BSP V1.03"),
        ] {
            for input in [root, path.as_path()] {
                assert_eq!(sdk_version(id, input).as_deref(), Some(expected));
            }
        }
        assert_eq!(sdk_version("codebase", root), None);
    }
}
