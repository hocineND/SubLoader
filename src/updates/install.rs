//! Verify the installer again immediately before requesting a Windows launch.
use super::{download, Asset, Progress, MAX_BYTES, SETUP, USER_AGENT};
use sha2::{Digest, Sha256};
use std::{io::Read, path::PathBuf, time::Duration};

#[derive(Debug)]
pub(super) struct Ready {
    pub path: PathBuf,
    pub asset: Asset,
}

fn staging() -> Result<PathBuf, String> {
    let root = crate::preferences::path()?.with_file_name("updates");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    crate::extension_registry::ordinary(&root, true)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let dir = root.join(format!("{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub(super) fn release(asset: Asset, tag: String, progress: &Progress) -> Result<Ready, String> {
    let path = download::fetch(&asset, &tag, &staging()?, progress)?;
    Ok(Ready { path, asset })
}

fn extract(
    file: std::fs::File,
    run: u64,
    sha: &str,
    progress: &Progress,
    path: PathBuf,
) -> Result<Ready, String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "Invalid build archive")?;
    if zip.len() > 10 {
        return Err("Unexpected build contents".into());
    }
    let mut read = |name: &str| -> Result<String, String> {
        let mut text = String::new();
        zip.by_name(name)
            .map_err(|_| "Missing build metadata")?
            .take(16385)
            .read_to_string(&mut text)
            .map_err(|_| "Invalid build metadata")?;
        if text.len() > 16384 {
            return Err("Build metadata too large".into());
        }
        Ok(text)
    };
    let info = read("BUILD.txt")?;
    for expected in [format!("Commit: {sha}"), format!("Run: {run}")] {
        if !info.lines().any(|line| line == expected) {
            return Err("Build identity mismatch".into());
        }
    }
    let sums = read("SHA256SUMS.txt")?;
    let mut matches = sums
        .lines()
        .filter_map(|line| line.strip_suffix(&format!("  {SETUP}")));
    let hash = matches.next().ok_or("Missing installer checksum")?;
    if matches.next().is_some() {
        return Err("Duplicate installer checksum".into());
    }
    let entry = zip.by_name(SETUP).map_err(|_| "Installer missing")?;
    let asset = Asset {
        id: 0,
        name: SETUP.into(),
        size: entry.size(),
        digest: Some(format!("sha256:{hash}")),
    };
    download::save(entry, &asset, &path, progress)?;
    Ok(Ready { path, asset })
}

pub(super) fn test_build(
    package: Asset,
    run: u64,
    sha: String,
    progress: &Progress,
) -> Result<Ready, String> {
    if package.id == 0 || package.checksum().is_none() || !(1..=MAX_BYTES).contains(&package.size) {
        return Err("GitHub did not provide a valid artifact checksum or size.".into());
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(12))
        .referer(false)
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let u = a.url();
            let host = u.host_str().unwrap_or("");
            if a.previous().len() <= 4
                && u.scheme() == "https"
                && u.port_or_known_default() == Some(443)
                && u.username().is_empty()
                && u.password().is_none()
                && (host.ends_with(".blob.core.windows.net")
                    || host.ends_with(".actions.githubusercontent.com")
                    || download::allowed_redirect(u))
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| "Cannot start download")?;
    let response = client
        .get(format!(
            "https://nightly.link/hocineND/SubLoader/actions/artifacts/{}.zip",
            package.id
        ))
        .send()
        .map_err(|_| "Unable to reach nightly.link. Try again later.")?;
    if response.status().as_u16() != 200 {
        return Err(format!(
            "Test download unavailable (HTTP {}). Check for updates again.",
            response.status().as_u16()
        ));
    }
    let dir = staging()?;
    let archive = dir.join("package.zip");
    download::save(response, &package, &archive, progress)?;
    let result = verified_file(&archive, &package)
        .and_then(|f| extract(f, run, &sha, &Progress::default(), dir.join(SETUP)));
    let _ = std::fs::remove_file(archive);
    if progress.cancel.load(std::sync::atomic::Ordering::Acquire) {
        if let Ok(ready) = result {
            ready.discard();
        }
        return Err("Download cancelled.".into());
    }
    result
}

fn verified_file(path: &std::path::Path, asset: &Asset) -> Result<std::fs::File, String> {
    crate::extension_registry::ordinary(path, false)?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let mut file = options.open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut (&mut file).take(MAX_BYTES + 1), &mut hash)
        .map_err(|e| e.to_string())?;
    if size != asset.size
        || !format!("{:x}", hash.finalize())
            .eq_ignore_ascii_case(asset.checksum().ok_or("Missing checksum")?)
    {
        return Err("Installer changed. Download again.".into());
    }
    std::io::Seek::rewind(&mut file).map_err(|e| e.to_string())?;
    Ok(file)
}
impl Ready {
    fn verified(&self) -> Result<std::fs::File, String> {
        if self.asset.name != SETUP {
            return Err("Unexpected installer name.".into());
        }
        verified_file(&self.path, &self.asset)
    }
    pub(super) fn discard(self) {
        // Remove only the unchanged file that this transfer staged.
        if self.verified().is_err() {
            return;
        }
        if std::fs::remove_file(&self.path).is_ok() {
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }

    pub(super) fn launch(&self, automatic: bool) -> Result<(), String> {
        #[cfg(not(windows))]
        let _ = automatic;
        let _guard = self.verified()?;
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "shell32")]
            unsafe extern "system" {
                fn ShellExecuteW(
                    hwnd: usize,
                    op: *const u16,
                    file: *const u16,
                    args: *const u16,
                    dir: *const u16,
                    show: i32,
                ) -> isize;
            }
            let file: Vec<u16> = self.path.as_os_str().encode_wide().chain([0]).collect();
            let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
            // Use fixed setup options only. Keep the Windows shell and security prompts.
            let args: Vec<u16> = "/SILENT /SP- /NORESTART /NOCLOSEAPPLICATIONS /SUBLOADERUPDATE=1"
                .encode_utf16()
                .chain([0])
                .collect();
            let result = unsafe {
                ShellExecuteW(
                    0,
                    verb.as_ptr(),
                    file.as_ptr(),
                    if automatic {
                        args.as_ptr()
                    } else {
                        std::ptr::null()
                    },
                    std::ptr::null(),
                    1,
                )
            };
            if result > 32 {
                return Ok(());
            }
        }
        Err("Setup did not start. Check Windows security notifications.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn package_identity_checksum_and_post_download_mutation() {
        let dir = std::env::temp_dir().join(format!("subloader-install-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let archive = dir.join("package.zip");
        let target = dir.join(SETUP);
        let mut writer = zip::ZipWriter::new(std::fs::File::create_new(&archive).unwrap());
        let sha = "a".repeat(40);
        let data = "test fixture";
        let manifest = format!("{:x}  {SETUP}\n", Sha256::digest(data));
        for (name, body) in [
            ("BUILD.txt", format!("Commit: {sha}\nRun: 32\n")),
            ("SHA256SUMS.txt", manifest),
            (SETUP, data.to_owned()),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(body.as_bytes()).unwrap();
        }
        drop(writer.finish().unwrap());
        let unpack = |run| {
            extract(
                std::fs::File::open(&archive).unwrap(),
                run,
                &sha,
                &Progress::default(),
                target.clone(),
            )
        };
        assert!(unpack(31).is_err());
        assert!(!target.exists());
        let ready = unpack(32).unwrap();
        assert!(ready.verified().is_ok());
        std::fs::write(&target, "fake fixture").unwrap();
        assert!(ready.verified().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "Explicit online Windows smoke test, never runs the downloaded installer"]
    fn anonymous_dev_download() {
        let client = reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let build = super::super::builds::discover(&client)
            .unwrap()
            .expect("No unexpired dev package");
        println!(
            "Testing public artifact {} from run {}",
            build.artifact.id, build.run
        );
        let ready = test_build(build.artifact, build.run, build.sha, &Progress::default()).unwrap();
        drop(ready.verified().unwrap());
        std::fs::remove_file(&ready.path).unwrap();
        std::fs::remove_dir(ready.path.parent().unwrap()).unwrap();
    }
}
