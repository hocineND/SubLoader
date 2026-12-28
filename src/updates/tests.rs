use super::*;
use sha2::{Digest, Sha256};
use std::fs;

const DATA: &[u8] = b"offline update test, no executable";

fn release(tag: &str, prerelease: bool) -> Release {
    Release {
        tag_name: tag.into(), prerelease, draft: false,
        assets: [PORTABLE, SETUP].iter().enumerate().map(|(i, name)| Asset {
            id: i as u64 + 1, name: (*name).into(), size: DATA.len() as u64,
            digest: Some(format!("sha256:{:x}", Sha256::digest(DATA))),
        }).collect(),
    }
}

fn stable(releases: &[Release]) -> Outcome {
    select(releases, "1.0.0", "unknown", 0, Channel::Stable).unwrap()
}

#[test]
fn stable_is_numeric_strict_and_never_downgrades() {
    let mut draft = release("v8.0.0", false);
    draft.draft = true;
    let r = [release("v1.0.2", false), release("v1.0.10", false), draft,
             release("v9.0.0", true), release("v2.0.0/evil", false)];
    assert_eq!(stable(&r), Outcome::Available(r[1].candidate().unwrap()));
    assert_eq!(stable(&[release("v1.0.0", false)]), Outcome::Current);
    assert_eq!(stable(&[release("v0.9.9", false)]), Outcome::Current);
    assert_eq!(stable(&[release("v0.7.0", true)]), Outcome::NoCompatibleRelease);
}

#[test]
fn development_requires_a_newer_run_and_different_commit() {
    let sha = "a".repeat(40);
    let r = [release(&format!("dev-42-{sha}"), true), release("v3.0.0", false)];
    let dev = |s: &str, run| select(&r, "1.0.0", s, run, Channel::Development).unwrap();
    assert_eq!(dev("unknown", 41), Outcome::Available(r[0].candidate().unwrap()));
    assert_eq!(dev(&sha, 41), Outcome::Current);
    assert_eq!(dev("unknown", 43), Outcome::Current);
}

#[test]
fn require_both_unique_assets_with_trusted_metadata() {
    let mut r = release("v1.0.1", false);
    let extra = r.assets[0].clone();
    r.assets.push(extra);
    assert!(r.candidate().is_none());
    r.assets.pop();
    r.assets[0].id = 0;
    assert!(r.candidate().is_none());
    r.assets[0].id = 1;
    r.assets[0].size = MAX_BYTES + 1;
    assert!(r.candidate().is_none());
    r.assets[0].size = 1;
    r.assets[1].digest = None;
    assert!(r.candidate().is_none());
    r.assets[1].digest = Some("sha256:bad".into());
    assert!(r.candidate().is_none());
    r.assets.pop();
    assert!(r.candidate().is_none());
}

#[test]
fn only_expected_https_redirects() {
    let allowed = |s| download::allowed_redirect(&reqwest::Url::parse(s).unwrap());
    assert!(allowed("https://release-assets.githubusercontent.com/asset?temporary=1"));
    assert!(allowed("https://objects.githubusercontent.com/asset"));
    for url in ["http://release-assets.githubusercontent.com/",
                "https://objects.githubusercontent.com.example.org/",
                "https://unrelated.example.org/",
                "https://user@release-assets.githubusercontent.com/",
                "https://objects.githubusercontent.com:8443/"] {
        assert!(!allowed(url));
    }
}

#[test]
fn verify_before_exposing_a_file_and_never_replace() {
    let folder = std::env::temp_dir().join(format!("subloader-update-test-{}-{}",
        std::process::id(), std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&folder).unwrap();
    let target = folder.join("example.bin");
    let asset = release("v1.0.1", false).candidate().unwrap().installer;
    for bytes in [&DATA[..5], &[0u8; DATA.len()][..], &[0u8; DATA.len()+1][..]] {
        assert!(download::save(bytes, &asset, &target, &Progress::default()).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Release);
    assert!(download::save(DATA, &asset, &target, &progress).is_err());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    progress.cancel.store(false, Ordering::Release);
    download::save(DATA, &asset, &target, &progress).unwrap();
    assert_eq!(progress.bytes.load(Ordering::Relaxed), asset.size);
    assert_eq!(fs::read(&target).unwrap(), DATA);
    #[cfg(windows)]
    {
        let mut stream = target.as_os_str().to_os_string();
        stream.push(":Zone.Identifier");
        assert!(fs::read_to_string(stream).unwrap().contains("ZoneId=3"));
    }
    fs::write(&target, b"existing file").unwrap();
    assert!(download::save(DATA, &asset, &target, &Progress::default()).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"existing file");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn closing_waits_for_the_download_worker() {
    let mut updater = Updater::default();
    assert!(!updater.defer_exit());
    let progress = Arc::new(Progress::default());
    updater.transfer = Some((progress.clone(), 42));
    assert!(updater.defer_exit());
    assert!(progress.cancel.load(Ordering::Acquire));
}
