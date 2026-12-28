use super::*;
use sha2::{Digest, Sha256};
use std::fs;

const DATA: &[u8] = b"offline update test, no executable";

fn release(tag: &str, prerelease: bool) -> Release {
    Release {
        tag_name: tag.into(), prerelease, draft: false,
        assets: [SETUP].iter().enumerate().map(|(i, name)| Asset {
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
fn require_unique_installer_with_trusted_metadata() {
    let mut r = release("v1.0.1", false);
    assert!(r.candidate().is_some());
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
    r.assets[0].digest = None;
    assert!(r.candidate().is_none());
    r.assets[0].digest = Some("sha256:bad".into());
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

fn package(run: u64) -> builds::Build {
    builds::Build {
        run,
        sha: "a".repeat(40),
        number: 3,
        artifact:Asset{id:1,name:"artifact".into(),size:100,digest:None},
    }
}

#[test]
fn stable_never_requests_actions_and_explains_the_channel() {
    let checked = report(
        Channel::Stable,
        "unknown",
        0,
        Ok(Outcome::NoCompatibleRelease),
        || panic!("Stable must only query Releases"),
    );
    assert!(checked.build.is_none() && checked.available.is_none());
    assert!(checked.message.contains("Development"));
}

#[test]
fn development_compares_original_run_ids_and_commits() {
    let latest = 52_207_551_004;
    let check = |sha: &str, run| {
        report(
            Channel::Development,
            sha,
            run,
            Ok(Outcome::NoCompatibleRelease),
            || Ok(Some(package(latest))),
        )
    };
    let old = "b".repeat(40);
    let checked = check(&old, latest - 1);
    assert_eq!(checked.build, Some(package(latest)));
    assert!(checked.available.is_none() && !checked.error);
    assert!(check(&old, latest + 1).build.is_none());
    assert!(check(&old, latest).build.is_none());
    assert!(check(&"A".repeat(40), latest - 1).build.is_none());
}

#[test]
fn a_failed_source_does_not_hide_other_updates_or_report_current() {
    let tag = format!("dev-42-{}", "c".repeat(40));
    let published = || Ok(Outcome::Available(release(&tag, true).candidate().unwrap()));
    let old = "b".repeat(40);
    let failed = || Err("GitHub HTTP 503".into());
    let partial = report(Channel::Development, &old, 41, published(), failed);
    assert!(partial.error && partial.available.is_some());
    let partial = report(Channel::Development, &old, 41, Err("offline".into()), || {
        Ok(Some(package(43)))
    });
    assert!(partial.error && partial.build.is_some());
    let failed = report(Channel::Development, &old, 41, Ok(Outcome::Current), failed);
    assert!(failed.error && failed.message.contains("503") && !failed.message.contains("up to date"));
    let both = report(Channel::Development, &old, 41, published(), || {
        Ok(Some(package(43)))
    });
    assert!(both.available.is_some() && both.build.is_some());
    let duplicate = report(Channel::Development, &old, 41, published(), || {
        Ok(Some(builds::Build {
            sha: "c".repeat(40),
            ..package(43)
        }))
    });
    assert!(duplicate.available.is_some() && duplicate.build.is_none());
}

#[test]
fn no_background_checks_without_consent_or_when_preferences_change_mid_session() {
    let mut updater = Updater::default();
    let ctx = egui::Context::default();
    updater.schedule(&ctx, false, false, Channel::Stable);
    assert!(updater.startup_handled && updater.pending.is_none());
    updater.schedule(&ctx, true, false, Channel::Development);
    assert!(updater.pending.is_none());
}

#[test]
fn switching_channel_clears_the_build_notice_and_downloads() {
    let ctx = egui::Context::default();
    let mut updater = Updater::default();
    let (tx, rx) = mpsc::channel();
    updater.pending = Some(rx);
    tx.send(Ok(Job::Checked(Report {
        available: release("v1.1.0", false).candidate(),
        build: Some(package(45)),
        ..Default::default()
    })))
    .ok()
    .unwrap();
    updater.poll(&ctx);
    assert!(updater.notice && updater.build.is_some() && updater.available.is_some());
    updater.clear_check();
    assert!(!updater.notice && updater.build.is_none() && updater.available.is_none());
}

#[test]
fn only_automatic_mode_starts_a_verified_download() {
    let candidate = || release("v1.1.0", false).candidate();
    let mut updater = Updater::default();
    let published = || Report { available: candidate(), ..Default::default() };
    assert!(updater.checked(published()).is_none());
    assert!(updater.notice);
    updater.automatic = true;
    assert!(matches!(updater.checked(published()), Some(Package::Release(_, tag)) if tag=="v1.1.0"));
    assert!(updater.checked(Report::default()).is_none());

    let dev = |build| Report { build: Some(build), ..Default::default() };
    let mut build = package(47);
    assert!(updater.checked(dev(package(47))).is_none());
    build.artifact.digest = candidate().unwrap().installer.digest;
    build.artifact.size = MAX_BYTES + 1;
    assert!(updater.checked(dev(build)).is_none());
    let mut build = package(48);
    build.artifact.digest = candidate().unwrap().installer.digest;
    let both = Report { available: candidate(), ..dev(build) };
    assert!(matches!(updater.checked(both), Some(Package::Test(_, 48, _))));
    updater.pause();
    assert!(updater.checked(published()).is_none());
}

#[test]
fn countdown_requires_thirty_visible_idle_seconds() {
    let mut countdown = Countdown::default();
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    assert_eq!(countdown.tick(start, true), Some(30));
    assert_eq!(countdown.tick(at(1), true), Some(29));
    assert_eq!(countdown.tick(at(2), false), None);
    assert_eq!(countdown.tick(at(4), true), Some(30));
    assert_eq!(countdown.tick(at(5), true), Some(29));
    assert_eq!(countdown.tick(at(100), true), Some(30));
    for second in 1..=30 {
        assert_eq!(countdown.tick(at(100+second), true), Some(30-second));
    }
}

fn queued_installer(label: &str) -> (Updater, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("subloader-queued-{label}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join(SETUP);
    let asset = release("v1.0.1", false).candidate().unwrap().installer;
    download::save(DATA, &asset, &path, &Progress::default()).unwrap();
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(Job::Saved(install::Ready { path: path.clone(), asset }))).ok().unwrap();
    let mut updater = Updater::default();
    updater.automatic = true;
    updater.next_check = Some(Instant::now() + INTERVAL);
    updater.pending = Some(rx);
    updater.transfer = Some((Arc::new(Progress::default()), DATA.len() as u64));
    (updater, path)
}

#[test]
fn late_cancel_discards_a_queued_success_instead_of_launching() {
    let (mut updater, path) = queued_installer("cancel");
    updater.cancel();
    updater.poll(&egui::Context::default());
    assert!(updater.ready.is_none() && updater.pending.is_none());
    assert!(!updater.automatic && updater.next_check.is_none());
    assert!(!path.exists());
}

#[test]
fn busy_and_postponed_updates_cannot_install() {
    let (mut updater, path) = queued_installer("later");
    let ctx = egui::Context::default();
    updater.poll(&ctx);
    assert!(updater.ready.is_some() && updater.automatic);
    updater.install_blocked = true;
    updater.install(&ctx, true);
    assert!(updater.ready.is_some());
    updater.install_blocked = false;
    updater.countdown.tick(Instant::now(), true);
    updater.prompt(&ctx, true);
    assert!(updater.countdown.last.is_none());
    updater.pause();
    updater.install(&ctx, true);
    assert!(updater.ready.is_some() && updater.next_check.is_none());
    updater.clear_check();
    assert!(updater.ready.is_none() && !path.exists());
}
