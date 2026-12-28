//! Manual, read-only release discovery and user-initiated downloads.
mod download;
#[cfg(test)]
mod tests;

use crate::icons::{self, Icon};
use eframe::egui;
use serde::Deserialize;
use std::{
    io::Read,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::Duration,
};

const REPOSITORY: &str = "https://github.com/hocineND/SubLoader/releases";
const API: &str = "https://api.github.com/repos/hocineND/SubLoader/releases";
const USER_AGENT: &str = concat!("SubLoader/", env!("CARGO_PKG_VERSION"));
const PORTABLE: &str = "subloader.exe";
const SETUP: &str = "SubLoader-Setup-x64.exe";
const MAX_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
pub(crate) enum Channel {
    #[default]
    Stable,
    Development,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Clone, Deserialize, Debug, PartialEq, Eq)]
struct Asset {
    #[serde(default)]
    id: u64,
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

impl Asset {
    fn checksum(&self) -> Option<&str> {
        let hash = self.digest.as_deref()?.strip_prefix("sha256:")?;
        (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Candidate {
    tag: String,
    installer: Asset,
    portable: Asset,
}

impl Release {
    fn candidate(&self) -> Option<Candidate> {
        let find = |name: &str| {
            let mut matching = self.assets.iter().filter(|a| a.name == name);
            let a = matching.next()?;
            if matching.next().is_some() || a.id == 0 || !(1..=MAX_BYTES).contains(&a.size) {
                return None;
            }
            a.checksum()?;
            Some(a.clone())
        };
        let installer = find(SETUP)?;
        let portable = find(PORTABLE)?;
        (installer.id != portable.id).then(|| Candidate {
            tag: self.tag_name.clone(), installer, portable,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Current,
    Available(Candidate),
    NoCompatibleRelease,
    Saved(PathBuf),
}

fn number(value: &str) -> Option<u64> {
    if value.is_empty() || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn version(value: &str) -> Option<(u64, u64, u64)> {
    let mut parts = value.split('.');
    let parsed = (number(parts.next()?)?, number(parts.next()?)?, number(parts.next()?)?);
    parts.next().is_none().then_some(parsed)
}

fn dev_tag(tag: &str) -> Option<(u64, &str)> {
    let (run, sha) = tag.strip_prefix("dev-")?.split_once('-')?;
    let run = number(run)?;
    (run > 0 && sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((run, sha))
}

fn select(releases: &[Release], installed: &str, sha: &str, run: u64, channel: Channel)
    -> Result<Outcome, String>
{
    let eligible = releases.iter().filter(|r| !r.draft);
    match channel {
        Channel::Stable => {
            let current = version(installed).ok_or("Unsupported installed version")?;
            let best = eligible.filter(|r| !r.prerelease).filter_map(|r| {
                Some((version(r.tag_name.strip_prefix('v')?)?, r.candidate()?))
            }).max_by_key(|(v, _)| *v);
            Ok(match best {
                Some((v, release)) if v > current => Outcome::Available(release),
                Some(_) => Outcome::Current,
                None => Outcome::NoCompatibleRelease,
            })
        }
        Channel::Development => {
            let best = eligible.filter(|r| r.prerelease).filter_map(|r| {
                let (n, commit) = dev_tag(&r.tag_name)?;
                Some((n, commit, r.candidate()?))
            }).max_by_key(|(n, _, _)| *n);
            Ok(match best {
                Some((n, commit, release)) if !commit.eq_ignore_ascii_case(sha) && n > run =>
                    Outcome::Available(release),
                Some(_) => Outcome::Current,
                None => Outcome::NoCompatibleRelease,
            })
        }
    }
}

fn check(channel: Channel) -> Result<Outcome, String> {
    let client = reqwest::blocking::Client::builder().user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none())
        .build().map_err(|_| "Cannot create update client")?;
    let response = client.get(format!("{API}?per_page=100"))
        .header("Accept", "application/vnd.github+json")
        .send().map_err(|_| "GitHub update request failed")?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err("GitHub rate limit reached. Try again later.".into()),
        n => return Err(format!("GitHub HTTP {n}")),
    }
    let mut body = Vec::new();
    response.take(4 * 1024 * 1024 + 1).read_to_end(&mut body)
        .map_err(|_| "Cannot read release metadata")?;
    if body.len() > 4 * 1024 * 1024 {
        return Err("Release metadata too large".into());
    }
    let releases: Vec<Release> = serde_json::from_slice(&body)
        .map_err(|_| "Invalid GitHub release metadata")?;
    select(&releases, env!("CARGO_PKG_VERSION"), env!("SUBLOADER_BUILD_SHA"),
           env!("SUBLOADER_BUILD_RUN").parse().unwrap_or(0), channel)
}

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    bytes: AtomicU64,
}

#[derive(Default)]
pub(crate) struct Updater {
    pending: Option<Receiver<Result<Outcome, String>>>,
    available: Option<Candidate>,
    transfer: Option<(Arc<Progress>, u64)>,
    message: String,
    error: bool,
    exit_after_cancel: bool,
}

impl Updater {
    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Result<Outcome, String> + Send + 'static) {
        let wake = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.error = false;
        std::thread::spawn(move || {
            let _ = tx.send(job());
            wake.request_repaint();
        });
    }

    // Do not tear down the process while a worker still owns a .part file.
    pub(crate) fn defer_exit(&mut self) -> bool {
        let Some((progress, _)) = &self.transfer else { return false };
        progress.cancel.store(true, Ordering::Release);
        self.exit_after_cancel = true;
        true
    }

    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => Err("Update worker stopped. Try again.".into()),
            Err(mpsc::TryRecvError::Empty) => {
                if self.exit_after_cancel {
                    let dialog = egui::Modal::new(egui::Id::new("cancel_update")).show(ctx, |ui| {
                        ui.heading("Cancelling update download");
                        ui.label("Waiting for the current network request to finish before closing.");
                        if ui.button("Keep SubLoader open").clicked() { ui.close(); }
                    });
                    if dialog.should_close() { self.exit_after_cancel = false; }
                }
                ctx.request_repaint_after(Duration::from_millis(120));
                return;
            }
        };
        self.pending = None;
        self.transfer = None;
        if std::mem::take(&mut self.exit_after_cancel) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.error = result.is_err();
        self.message = match result {
            Ok(Outcome::Current) => "You are up to date.".into(),
            Ok(Outcome::NoCompatibleRelease) =>
                "No compatible release is published for this channel.".into(),
            Ok(Outcome::Available(candidate)) => {
                self.available = Some(candidate);
                String::new()
            }
            Ok(Outcome::Saved(path)) => format!("Size and SHA-256 verified. Saved to {}", path.display()),
            Err(message) => message,
        };
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, channel: &mut Channel) {
        ui.heading("Software updates");
        let sha = env!("SUBLOADER_BUILD_SHA");
        ui.label(format!("Installed {} · {}", env!("CARGO_PKG_VERSION"), &sha[..sha.len().min(12)]));
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            let old = *channel;
            ui.radio_value(channel, Channel::Stable, "Stable — recommended");
            ui.radio_value(channel, Channel::Development, "Development — testing builds");
            if old != *channel {
                self.available = None;
                self.message.clear();
                self.error = false;
            }
            if *channel == Channel::Development {
                ui.weak("Development builds may contain bugs.");
            }
            if ui.add(icons::button(ui, Icon::ArrowSync, "Check for updates")).clicked() {
                let selected = *channel;
                self.available = None;
                self.message = "Checking GitHub…".into();
                self.start(ui.ctx(), move || check(selected));
            }
        });
        if let Some(release) = &self.available {
            ui.strong(format!("Available · {}", release.tag));
            ui.hyperlink_to("Release notes", format!("{REPOSITORY}/tag/{}", release.tag));
            ui.label("Choose a folder for the download. SubLoader never runs or installs the file.");
            let mut choice = None;
            ui.horizontal_wrapped(|ui| {
                for (name, asset) in [("Installer", &release.installer), ("Portable", &release.portable)] {
                    let label = format!("Download {} · {:.1} MiB", name.to_lowercase(), asset.size as f64 / 1048576.);
                    let button = icons::button(ui, Icon::ArrowDownload, &label);
                    let response = ui.add_enabled(self.pending.is_none(), button);
                    if response.clicked() {
                        choice = Some(asset.clone());
                    }
                }
            });
            if let Some(asset) = choice {
                let tag = release.tag.clone();
                if let Some(folder) = rfd::FileDialog::new().set_title("Save SubLoader update in").pick_folder() {
                    let progress = Arc::new(Progress::default());
                    self.transfer = Some((progress.clone(), asset.size));
                    self.message = format!("Downloading {}", asset.name);
                    self.start(ui.ctx(), move || download::fetch(&asset, &tag, &folder, &progress).map(Outcome::Saved));
                }
            }
        }
        if let Some((progress, total)) = &self.transfer {
            let received = progress.bytes.load(Ordering::Relaxed);
            ui.add(egui::ProgressBar::new(received as f32 / *total as f32).show_percentage());
            let stopping = progress.cancel.load(Ordering::Relaxed);
            if ui.add_enabled(!stopping, egui::Button::new(if stopping { "Cancelling…" } else { "Cancel download" })).clicked() {
                progress.cancel.store(true, Ordering::Release);
                self.message = "Cancelling after the current network read…".into();
            }
        } else if self.pending.is_some() {
            ui.spinner();
        }
        if !self.message.is_empty() {
            if self.error {
                ui.colored_label(ui.visuals().error_fg_color, &self.message);
            } else {
                ui.label(&self.message);
            }
        }
        ui.hyperlink_to("View all releases", REPOSITORY);
        ui.weak("A matching checksum verifies the download. These files are unsigned. Respect Windows security warnings.");
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        if let Some((progress, _)) = &self.transfer {
            progress.cancel.store(true, Ordering::Release);
        }
    }
}
