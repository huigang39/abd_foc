//! Release discovery only. URLs and signature keys always come from Store.
use super::*;
use std::collections::BTreeSet;

pub(super) fn parse_tag(tag: &str) -> Option<Version> {
    let raw = tag.strip_prefix('v').unwrap_or(tag);
    let v = Version::parse(raw).ok()?;
    (raw.len() <= 64 && v.build.is_empty() && v.to_string() == raw).then_some(v)
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
}
#[derive(Deserialize)]
struct Listing {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
impl Listing {
    fn version(&self) -> Option<Version> {
        let v = parse_tag(&self.tag_name)?;
        let has = |name: &str| self.assets.iter().any(|a| a.name == name && a.state == "uploaded");
        (!self.draft && self.tag_name.starts_with('v') && self.prerelease == !v.pre.is_empty()
            && has(FEED)
            && (has(&package::archive_name(&v)) || has(&package::legacy_archive_name(&v))))
            .then_some(v)
    }
}

impl Store {
    pub fn local_versions(&self) -> BTreeSet<Version> {
        let mut versions = BTreeSet::from([self.root.version.clone()]);
        for item in fs::read_dir(&self.home).into_iter().flatten().flatten() {
            if let Some(v) = item.file_name().to_str().and_then(parse_tag)
                && item.file_name() == v.to_string().as_str()
                && item.file_type().is_ok_and(|t| t.is_dir())
                && let Ok(feed) = limited(&item.path().join(FEED), MAX_FEED)
                && self.decode_release(&feed).is_ok_and(|doc| doc.version == v)
            {
                // Full file verification runs again before scheduling and launching.
                versions.insert(v);
            }
        }
        versions
    }

    pub fn online_versions(&self) -> Result<BTreeSet<Version>> {
        let tmp = tempfile::tempdir().map_err(err)?;
        // An anonymous GitHub API quota can be exhausted even while the signed
        // stable channel on github.com is available. Discovery never stages it.
        self.list_releases(&tmp.path().join("releases.json")).or_else(|_| {
            let (_, stable) = self.stable_manifest(tmp.path())?;
            Ok(BTreeSet::from([stable.version]))
        })
    }

    fn list_releases(&self, file: &Path) -> Result<BTreeSet<Version>> {
        let mut versions = BTreeSet::new();
        for page in 1..=32 {
            let url = format!("https://api.github.com/repos/{}/releases?per_page=30&page={page}", self.repository());
            download(&url, file, MAX_FEED)?;
            let list: Vec<Listing> = serde_json::from_slice(&limited(file, MAX_FEED)?).map_err(err)?;
            versions.extend(list.iter().filter_map(Listing::version));
            if list.len() < 30 { break; }
        }
        if versions.is_empty() {
            return Err("未找到兼容的 Windows 版本".into());
        }
        Ok(versions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_matching_public_releases_are_selectable() {
        let mut listing = Listing {
            tag_name: "v0.2.1-rc.1".into(), draft: false, prerelease: true,
            assets: [FEED,"RTStudio-0.2.1-rc.1-windows-x64.zip"].map(|name| Asset {
                name:name.into(), state:"uploaded".into()
            }).into(),
        };
        assert_eq!(listing.version(), parse_tag("0.2.1-rc.1"));
        listing.assets[1].name = "ABD-FOC-0.2.1-rc.1-windows-x64.zip".into();
        assert_eq!(listing.version(), parse_tag("0.2.1-rc.1"));
        listing.draft = true;
        assert!(listing.version().is_none());
        listing.draft = false;
        listing.assets[0].state = "new".into();
        assert!(listing.version().is_none());
        listing.assets[0].state = "uploaded".into();
        listing.tag_name = "v0.2.1".into();
        listing.prerelease = false;
        assert!(listing.version().is_none());
        for tag in ["../0.2.1", "v0.2.1+build", "vv1.0.0", "v1.0.0/other"] {
            assert!(parse_tag(tag).is_none());
        }
    }
}
