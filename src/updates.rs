//! Manual and opt-in automatic updates for stable releases and development builds.
mod builds;
mod download;
mod install;
#[cfg(test)]
mod tests;

use crate::icons::{self, Icon};
use eframe::egui;
use serde::Deserialize;
use std::{
    io::Read,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

const PROJECT: &str = "https://github.com/hocineND/SubLoader";
const API: &str = "https://api.github.com/repos/hocineND/SubLoader/releases";
const USER_AGENT: &str = concat!("SubLoader/", env!("CARGO_PKG_VERSION"));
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
        Some(Candidate {
            tag: self.tag_name.clone(),
            installer,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Current,
    Available(Candidate),
    NoCompatibleRelease,
}

fn number(value: &str) -> Option<u64> {
    if value.is_empty()
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    value.parse().ok()
}

fn version(value: &str) -> Option<(u64, u64, u64)> {
    let mut parts = value.split('.');
    let parsed = (
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    );
    parts.next().is_none().then_some(parsed)
}

fn dev_tag(tag: &str) -> Option<(u64, &str)> {
    let (run, sha) = tag.strip_prefix("dev-")?.split_once('-')?;
    let run = number(run)?;
    (run > 0 && sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())).then_some((run, sha))
}

fn select(
    releases: &[Release],
    installed: &str,
    sha: &str,
    run: u64,
    channel: Channel,
) -> Result<Outcome, String> {
    let eligible = releases.iter().filter(|r| !r.draft);
    match channel {
        Channel::Stable => {
            let current = version(installed).ok_or("Unsupported installed version")?;
            let best = eligible
                .filter(|r| !r.prerelease)
                .filter_map(|r| Some((version(r.tag_name.strip_prefix('v')?)?, r.candidate()?)))
                .max_by_key(|(v, _)| *v);
            Ok(match best {
                Some((v, release)) if v > current => Outcome::Available(release),
                Some(_) => Outcome::Current,
                None => Outcome::NoCompatibleRelease,
            })
        }
        Channel::Development => {
            let best = eligible
                .filter(|r| r.prerelease)
                .filter_map(|r| {
                    let (n, commit) = dev_tag(&r.tag_name)?;
                    Some((n, commit, r.candidate()?))
                })
                .max_by_key(|(n, _, _)| *n);
            Ok(match best {
                Some((n, commit, release)) if !commit.eq_ignore_ascii_case(sha) && n > run => {
                    Outcome::Available(release)
                }
                Some(_) => Outcome::Current,
                None => Outcome::NoCompatibleRelease,
            })
        }
    }
}

fn metadata<T: serde::de::DeserializeOwned>(
    client: &reqwest::blocking::Client,
    path: &str,
) -> Result<T, String> {
    let response = client
        .get(format!(
            "https://api.github.com/repos/hocineND/SubLoader/{path}"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|_| "GitHub update request failed")?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err("GitHub rate limit reached. Try again later.".into()),
        n => return Err(format!("GitHub HTTP {n}")),
    }
    let mut body = Vec::new();
    response
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "Cannot read update metadata")?;
    if body.len() > 4 * 1024 * 1024 {
        return Err("Update metadata too large".into());
    }
    serde_json::from_slice(&body).map_err(|_| "Invalid GitHub update metadata".into())
}

fn installed_run() -> u64 {
    env!("SUBLOADER_BUILD_RUN").parse().unwrap_or(0)
}

#[derive(Default)]
struct Report {
    available: Option<Candidate>,
    build: Option<builds::Build>,
    message: String,
    error: bool,
}

enum Job {
    Checked(Report),
    Saved(install::Ready),
}

// Keep both sources independent. A failed request must not mask a working
// source or turn into an "up to date" verdict.
fn report(
    channel: Channel,
    sha: &str,
    run: u64,
    published: Result<Outcome, String>,
    discover: impl FnOnce() -> Result<Option<builds::Build>, String>,
) -> Report {
    let mut result = Report::default();
    match published {
        Ok(Outcome::Available(release)) => result.available = Some(release),
        Ok(Outcome::Current) if channel == Channel::Stable => {
            result.message = "Stable is up to date.".into()
        }
        Ok(Outcome::NoCompatibleRelease) if channel == Channel::Stable => {
            result.message =
                "No compatible stable release. Select Development to check for Windows test builds."
                    .into()
        }
        Err(e) => {
            result.error = true;
            result.message = format!("Could not check releases. {e}");
        }
        _ => {}
    }
    if channel == Channel::Stable {
        return result;
    }

    let published = result.available.as_ref().and_then(|r| dev_tag(&r.tag));
    match discover() {
        Ok(Some(build))
            if build.run > run
                && !build.sha.eq_ignore_ascii_case(sha)
                && published.is_none_or(|(id, commit)| {
                    build.run > id && !build.sha.eq_ignore_ascii_case(commit)
                }) =>
        {
            result.build = Some(build);
        }
        Ok(latest) if result.available.is_none() && !result.error => {
            result.message = match latest {
                None => "No published update or active Windows test package found.".into(),
                Some(b) if b.sha.eq_ignore_ascii_case(sha) => {
                    format!("Your commit matches Windows test build #{}.", b.number)
                }
                Some(_) => "No newer development build found.".into(),
            };
        }
        Err(e) => {
            if !result.message.is_empty() {
                result.message.push(' ');
            }
            result
                .message
                .push_str(&format!("Could not check Windows test builds. {e}"));
            result.error = true;
        }
        _ => {}
    }
    result
}

fn check(channel: Channel) -> Result<Job, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Cannot create update client")?;
    let sha = env!("SUBLOADER_BUILD_SHA");
    let run = installed_run();
    let published = metadata::<Vec<Release>>(&client, "releases?per_page=100")
        .and_then(|items| select(&items, env!("CARGO_PKG_VERSION"), sha, run, channel));
    Ok(Job::Checked(report(channel, sha, run, published, || {
        builds::discover(&client)
    })))
}

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    bytes: AtomicU64,
}

const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const GRACE: Duration = Duration::from_secs(30);

enum Package {
    Test(Asset, u64, String),
    Release(Asset, String),
}

impl Package {
    fn asset(&self) -> &Asset {
        match self {
            Self::Test(asset, ..) | Self::Release(asset, _) => asset,
        }
    }

    fn fetch(self, progress: &Progress) -> Result<Job, String> {
        match self {
            Self::Test(asset, run, sha) => install::test_build(asset, run, sha, progress),
            Self::Release(asset, tag) => install::release(asset, tag, progress),
        }
        .map(Job::Saved)
    }
}

// Do not consume the grace period while the window is hidden or the machine sleeps.
#[derive(Default)]
struct Countdown {
    last: Option<Instant>,
    elapsed: Duration,
}

impl Countdown {
    fn tick(&mut self, now: Instant, visible: bool) -> Option<u64> {
        if !visible {
            *self = Self::default();
            return None;
        }
        if let Some(last) = self.last.replace(now) {
            let delta = now.saturating_duration_since(last);
            if delta > Duration::from_secs(3) {
                self.elapsed = Duration::ZERO;
            } else {
                self.elapsed += delta;
            }
        }
        Some(GRACE.as_secs().saturating_sub(self.elapsed.as_secs()))
    }
}

fn supports_automatic() -> bool {
    cfg!(windows) && installed_run() > 0 && env!("SUBLOADER_BUILD_SHA") != "unknown"
}

#[derive(Default)]
pub(crate) struct Updater {
    pending: Option<Receiver<Result<Job, String>>>,
    available: Option<Candidate>,
    build: Option<builds::Build>,
    startup_handled: bool,
    automatic: bool,
    countdown: Countdown,
    next_check: Option<Instant>,
    notice: bool,
    transfer: Option<(Arc<Progress>, u64)>,
    message: String,
    error: bool,
    exit_after_cancel: bool,
    ready: Option<install::Ready>,
    pub(crate) install_blocked: bool,
}

impl Updater {
    fn start(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce() -> Result<Job, String> + Send + 'static,
    ) {
        let wake = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.error = false;
        std::thread::spawn(move || {
            let _ = tx.send(job());
            wake.request_repaint();
        });
    }

    fn pause(&mut self) {
        self.automatic = false;
        self.next_check = None;
        self.countdown = Countdown::default();
    }

    fn clear_check(&mut self) {
        self.pause();
        if let Some(ready) = self.ready.take() {
            ready.discard();
        }
        self.available = None;
        self.build = None;
        self.notice = false;
        self.message.clear();
        self.error = false;
    }

    fn check_now(&mut self, ctx: &egui::Context, channel: Channel, automatic: bool) {
        if self.pending.is_some() {
            return;
        }
        self.clear_check();
        self.automatic = automatic && supports_automatic();
        if self.automatic {
            self.next_check = Some(Instant::now() + INTERVAL);
        }
        self.message = "Checking GitHub…".into();
        self.start(ctx, move || check(channel));
    }

    pub(crate) fn schedule(
        &mut self,
        ctx: &egui::Context,
        notify: bool,
        automatic: bool,
        channel: Channel,
    ) {
        let first = !std::mem::replace(&mut self.startup_handled, true);
        let automatic = automatic && supports_automatic();
        if first && (notify || automatic) {
            self.check_now(ctx, channel, automatic);
        }
        if automatic && self.pending.is_none() && self.ready.is_none() {
            if let Some(due) = self.next_check {
                let left = due.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    self.check_now(ctx, channel, true);
                } else {
                    ctx.request_repaint_after(left);
                }
            }
        }
    }

    fn package(&self) -> Option<Package> {
        let package = if let Some(build) = &self.build {
            Package::Test(build.artifact.clone(), build.run, build.sha.clone())
        } else {
            let release = self.available.as_ref()?;
            Package::Release(release.installer.clone(), release.tag.clone())
        };
        let asset = package.asset();
        asset.checksum()?;
        (asset.id > 0 && (1..=MAX_BYTES).contains(&asset.size)).then_some(package)
    }

    fn download(&mut self, ctx: &egui::Context, package: Package) {
        let progress = Arc::new(Progress::default());
        self.transfer = Some((progress.clone(), package.asset().size));
        self.message = "Downloading update…".into();
        self.start(ctx, move || package.fetch(&progress));
    }

    fn cancel(&mut self) {
        self.pause();
        if let Some((progress, _)) = &self.transfer {
            progress.cancel.store(true, Ordering::Release);
            self.message = "Cancelling after the current network read…".into();
        }
    }

    pub(crate) fn show_notice(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.notice && self.transfer.is_none() {
            return false;
        }
        let mut open = false;
        ui.horizontal_wrapped(|ui| {
            if let Some((progress, size)) = &self.transfer {
                let bytes = progress.bytes.load(Ordering::Relaxed);
                ui.strong(format!("Downloading update · {}%", bytes * 100 / size));
                if ui
                    .add_enabled(
                        !progress.cancel.load(Ordering::Acquire),
                        egui::Button::new("Cancel"),
                    )
                    .clicked()
                {
                    self.cancel();
                }
            } else {
                ui.strong(if self.error {
                    "Update needs attention"
                } else if self.ready.is_some() {
                    "Update ready"
                } else {
                    "Update available"
                });
                if ui.button("Dismiss").clicked() {
                    self.notice = false;
                }
            }
            open = ui.link("Review").clicked();
            if open {
                self.notice = false;
            }
        });
        open
    }

    // Do not tear down the process while a worker still owns a .part file.
    pub(crate) fn defer_exit(&mut self) -> bool {
        let Some((progress, _)) = &self.transfer else {
            return false;
        };
        progress.cancel.store(true, Ordering::Release);
        self.exit_after_cancel = true;
        true
    }

    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Update worker stopped. Try again.".into())
            }
            Err(mpsc::TryRecvError::Empty) => {
                if self.exit_after_cancel {
                    let dialog = egui::Modal::new(egui::Id::new("cancel_update")).show(ctx, |ui| {
                        ui.heading("Cancelling update download");
                        ui.label(
                            "Waiting for the current network request to finish before closing.",
                        );
                        if ui.button("Keep SubLoader open").clicked() {
                            ui.close();
                        }
                    });
                    if dialog.should_close() {
                        self.exit_after_cancel = false;
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(120));
                return;
            }
        };
        self.pending = None;
        let cancelled = self
            .transfer
            .take()
            .is_some_and(|(p, _)| p.cancel.load(Ordering::Acquire));
        if std::mem::take(&mut self.exit_after_cancel) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if cancelled {
            // Cancellation can race with the final verification or a queued success.
            if let Ok(Job::Saved(ready)) = result {
                ready.discard();
            }
            self.pause();
            self.notice = false;
            self.message = "Download cancelled.".into();
            return;
        }
        match result {
            Ok(Job::Checked(result)) => {
                if let Some(package) = self.checked(result) {
                    self.download(ctx, package);
                }
            }
            Ok(Job::Saved(ready)) => {
                self.ready = Some(ready);
                self.notice = true;
                self.message = "Installer verified. Ready to install.".into();
            }
            Err(message) => {
                self.error = true;
                self.notice = self.automatic;
                self.message = message;
            }
        }
        ctx.request_repaint();
    }

    fn checked(&mut self, result: Report) -> Option<Package> {
        self.available = result.available;
        self.build = result.build;
        self.error = result.error;
        self.message = result.message;
        self.notice = self.available.is_some()
            || (self.build.is_some()
                && installed_run() > 0
                && env!("SUBLOADER_BUILD_SHA") != "unknown")
            || (self.automatic && self.error);
        self.automatic.then(|| self.package()).flatten()
    }

    fn install(&mut self, ctx: &egui::Context, automatic: bool) {
        if self.install_blocked || (automatic && !self.automatic) {
            return;
        }
        let Some(ready) = self.ready.take() else {
            return;
        };
        self.pause();
        match ready.launch(automatic) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                self.error = true;
                self.notice = true;
                self.message = e;
                ready.discard();
            }
        }
    }

    pub(crate) fn prompt(&mut self, ctx: &egui::Context, hold: bool) {
        if !self.automatic || self.ready.is_none() {
            return;
        }
        let visible = !hold
            && !self.install_blocked
            && ctx.input(|i| {
                i.focused && i.viewport().minimized != Some(true) && !i.viewport().close_requested()
            });
        let Some(seconds) = self.countdown.tick(Instant::now(), visible) else {
            return;
        };
        let mut now = false;
        let mut later = false;
        let modal = egui::Modal::new(egui::Id::new("automatic_update")).show(ctx, |ui| {
            ui.set_max_width(360.);
            ui.heading(format!("SubLoader will restart in {seconds} s"));
            if let Some(build) = &self.build {
                ui.label(format!(
                    "Windows test build #{} · {}",
                    build.number,
                    &build.sha[..12]
                ));
            } else if let Some(release) = &self.available {
                ui.label(format!("Version {}", release.tag));
            }
            ui.label("The download is verified. Windows may ask about the unsigned installer.");
            ui.horizontal_wrapped(|ui| {
                now = ui.button("Install now").clicked();
                later = ui.button("Later").clicked();
            });
        });
        if later || modal.should_close() {
            self.pause();
            self.message = "Postponed until next launch. You can install manually now.".into();
        } else if now || seconds == 0 {
            self.install(ctx, true);
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        channel: &mut Channel,
        on_startup: &mut bool,
        automatic: &mut bool,
    ) {
        self.notice = false;
        ui.heading("Software updates");
        let sha = env!("SUBLOADER_BUILD_SHA");
        if sha != "unknown" {
            ui.label(format!("Installed commit · {}", &sha[..12]))
                .on_hover_text(format!("{sha} · GitHub run {}", installed_run()));
        } else {
            ui.weak("Local build · Unknown commit");
        }
        let mut changed = false;
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            let old = *channel;
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(channel, Channel::Stable, "Stable");
                ui.radio_value(channel, Channel::Development, "Development");
            });
            if old != *channel {
                changed = *automatic;
                *automatic = false;
                self.clear_check();
            }
            ui.weak(match channel {
                Channel::Stable => "Published stable releases only.",
                Channel::Development => {
                    "Prereleases and Windows test builds from the dev branch via nightly.link."
                }
            });
        });
        if changed {
            self.message = "Enable automatic updates again to use the new channel.".into();
        }
        let supported = supports_automatic();
        let toggle = ui.add_enabled(
            supported && (*automatic || self.pending.is_none()),
            egui::Checkbox::new(automatic, "Automatic updates"),
        );
        if toggle.changed() {
            if *automatic {
                self.check_now(ui.ctx(), *channel, true);
            } else {
                self.cancel();
            }
        }
        if supported {
            ui.weak("Check now, at startup and every 6 hours. Automatically download, verify and install unsigned updates. SubLoader reopens after setup. You have 30 seconds to postpone.");
        } else {
            ui.weak("Automatic updates require a Windows build with a known GitHub run.");
        }
        if !*automatic || !supported {
            ui.checkbox(on_startup, "Check GitHub at startup");
        }
        if ui
            .add_enabled(
                self.pending.is_none(),
                icons::button(ui, Icon::ArrowSync, "Check for updates"),
            )
            .clicked()
        {
            self.check_now(ui.ctx(), *channel, *automatic);
        }
        if let Some(build) = &self.build {
            ui.strong(format!(
                "Windows test build #{} · {}",
                build.number,
                &build.sha[..12]
            ))
            .on_hover_text(&build.sha);
        } else if let Some(release) = &self.available {
            ui.strong(format!("Available · {}", release.tag));
            ui.hyperlink_to(
                "Release notes",
                format!("{PROJECT}/releases/tag/{}", release.tag),
            );
        }
        if self.ready.is_none() && self.pending.is_none() {
            if let Some(package) = self.package() {
                let size = package.asset().size as f64 / 1048576.;
                if ui
                    .add(icons::button(
                        ui,
                        Icon::ArrowDownload,
                        &format!("Download update · {size:.1} MiB"),
                    ))
                    .clicked()
                {
                    self.download(ui.ctx(), package);
                }
            } else if self.build.is_some() {
                ui.label("The GitHub checksum or package size is missing or invalid. Installation is blocked.");
            }
        }
        if self.ready.is_some() {
            if self.install_blocked {
                ui.weak("Save edits and finish active tasks before installing.");
            } else if self.automatic {
                ui.weak("Automatic restart waits for active work and open previews. You can install manually after saving.");
            } else {
                ui.weak("Leave Launch SubLoader checked to reopen after setup.");
            }
            if ui
                .add_enabled(!self.install_blocked, egui::Button::new("Install update…"))
                .clicked()
            {
                let confirm = rfd::MessageDialog::new()
                    .set_title("Install SubLoader update?")
                    .set_description("Start the unsigned Windows installer and close SubLoader? Save any previews you want to keep first. Follow Windows security prompts.")
                    .set_buttons(rfd::MessageButtons::YesNo).show();
                if confirm == rfd::MessageDialogResult::Yes {
                    self.install(ui.ctx(), false);
                } else {
                    self.pause();
                }
            }
        }
        if let Some((progress, total)) = &self.transfer {
            let received = progress.bytes.load(Ordering::Relaxed);
            ui.add(egui::ProgressBar::new(received as f32 / *total as f32).show_percentage());
            let stopping = progress.cancel.load(Ordering::Relaxed);
            if ui
                .add_enabled(
                    !stopping,
                    egui::Button::new(if stopping {
                        "Cancelling…"
                    } else {
                        "Cancel download"
                    }),
                )
                .clicked()
            {
                self.cancel();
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
        ui.hyperlink_to("View all releases", format!("{PROJECT}/releases"));
        ui.weak("A matching checksum verifies the download. These files are unsigned. Respect Windows security warnings.");
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        self.cancel();
        if let Some(ready) = self.ready.take() {
            ready.discard();
        }
    }
}
