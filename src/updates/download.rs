//! Save verified release assets without launching anything or overwriting a file.
use super::{dev_tag, version, Asset, Progress, API, MAX_BYTES, PORTABLE, SETUP, USER_AGENT};
use reqwest::{blocking::Client, redirect::Policy, Url};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) fn allowed_redirect(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty() && url.password().is_none()
        && matches!(url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com"))
}

fn cancelled(progress: &Progress) -> Result<(), String> {
    if progress.cancel.load(Ordering::Acquire) {
        return Err("Download cancelled.".into());
    }
    Ok(())
}

pub(super) fn fetch(asset: &Asset, tag: &str, folder: &Path, progress: &Progress)
    -> Result<PathBuf, String>
{
    if tag.strip_prefix('v').and_then(version).is_none() && dev_tag(tag).is_none() {
        return Err("Invalid release tag.".into());
    }
    let filename = match asset.name.as_str() {
        PORTABLE => format!("SubLoader-{tag}-Portable-x64.exe"),
        SETUP => format!("SubLoader-{tag}-Setup-x64.exe"),
        _ => return Err("Unsupported update file.".into()),
    };
    let target = folder.join(filename);
    crate::extension_registry::ordinary(folder, true)?;
    if target.try_exists().map_err(|e| e.to_string())? {
        return Err("This update already exists. Choose another folder.".into());
    }
    if asset.id == 0 || asset.checksum().is_none() || !(1..=MAX_BYTES).contains(&asset.size) {
        return Err("Invalid update metadata.".into());
    }
    cancelled(progress)?;
    // Build the request from the fixed repository and a numeric asset id.
    // GitHub can stream the file directly or redirect to its asset CDN.
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .referer(false)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() > 3 || !allowed_redirect(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build().map_err(|_| "Cannot create update client.")?;
    let response = client.get(format!("{API}/assets/{}", asset.id))
        .header("Accept", "application/octet-stream")
        .send().map_err(|_| "Cannot reach the GitHub download. Try again.")?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err("GitHub rate limit reached. Try again later.".into()),
        404 => return Err("This update is no longer available. Check again.".into()),
        300..=399 => return Err("Unexpected download redirect. Check for updates again.".into()),
        n => return Err(format!("GitHub download failed (HTTP {n}).")),
    }
    if response.content_length().is_some_and(|n| n != asset.size) {
        return Err("The download size differs from the release information.".into());
    }
    save(response, asset, &target, progress)?;
    Ok(target)
}

struct Partial(PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

// Preserve Windows' Internet zone on the file, including its final hard link.
#[cfg(windows)]
fn mark_internet(path: &Path) -> Result<(), String> {
    let mut stream = path.as_os_str().to_os_string();
    stream.push(":Zone.Identifier");
    fs::write(stream, b"[ZoneTransfer]\r\nZoneId=3\r\n")
        .map_err(|_| "Cannot preserve the Windows Internet zone. Choose a local NTFS folder.".into())
}

pub(super) fn save(mut source: impl Read, asset: &Asset, target: &Path, progress: &Progress)
    -> Result<(), String>
{
    let expected = asset.checksum().ok_or("Missing update checksum.")?;
    if !(1..=MAX_BYTES).contains(&asset.size) {
        return Err("Invalid update size.".into());
    }
    cancelled(progress)?;
    let parent = target.parent().ok_or("Missing download folder.")?;
    crate::extension_registry::ordinary(parent, true)?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let path = parent.join(format!(".subloader-{}-{nonce}.part", std::process::id()));
    let file = OpenOptions::new().create_new(true).write(true).open(&path)
        .map_err(|e| format!("Cannot create the temporary download. {e}"))?;
    // Only guard a file we created. Drop the open writer before deleting it on Windows.
    let partial = Partial(path);
    let mut out = file;
    let mut digest = Sha256::new();
    let mut total = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        cancelled(progress)?;
        let n = source.read(&mut buf).map_err(|_| "Download interrupted. Try again.")?;
        if n == 0 { break; }
        total += n as u64;
        if total > asset.size { return Err("Update exceeded its advertised size.".into()); }
        out.write_all(&buf[..n]).map_err(|e| format!("Cannot write the download. {e}"))?;
        digest.update(&buf[..n]);
        progress.bytes.store(total, Ordering::Relaxed);
    }
    if total != asset.size { return Err("Incomplete update. Try downloading again.".into()); }
    if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(expected) {
        return Err("SHA-256 mismatch. The download was discarded.".into());
    }
    out.sync_all().map_err(|e| format!("Cannot finish saving the download. {e}"))?;
    drop(out);
    crate::extension_registry::ordinary(&partial.0, false)?;
    #[cfg(windows)]
    mark_internet(&partial.0)?;
    cancelled(progress)?;
    // A hard link exposes all verified bytes at once and fails if target already exists.
    fs::hard_link(&partial.0, target).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "File already exists. Choose another folder.".to_owned(),
        _ => format!("Cannot save the update. Try a local NTFS folder. {e}"),
    })
}
