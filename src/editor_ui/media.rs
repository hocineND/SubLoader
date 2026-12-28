//! Optional file-backed media for the subtitle editor. The parent transport
//! owns the clock, so unsupported files and absent tools leave scrubbing,
//! caption preview and silent playback available.
mod backend;
use backend::{Clip, Frame, Job, Video};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

struct Clock {
    position: u64,
    playing: bool,
    updated: Instant,
}
impl Clock {
    fn jump(&self, position: u64, playing: bool, now: Instant) -> bool {
        if self.playing != playing {
            return true;
        }
        if !playing {
            return self.position != position;
        }
        let elapsed = now.saturating_duration_since(self.updated).as_millis() as u64;
        position < self.position || self.position.saturating_add(elapsed).abs_diff(position) > 120
    }
}

struct Frames {
    video: Video,
    pending: Option<Frame>,
    last_frame: Instant,
    seen: bool,
}
impl Frames {
    // At most a few decoded images exist at once. Drop stale images if the
    // renderer was busy, and hold future frames until the transport is ready.
    fn ready(&mut self, position: u64) -> (Option<egui::ColorImage>, Option<bool>) {
        let mut newest = None;
        for _ in 0..5 {
            let (time, image) = match self.pending.take() {
                Some(frame) => frame,
                None => match self.video.frames.try_recv() {
                    Ok(frame) => frame,
                    Err(TryRecvError::Disconnected) => {
                        return (newest, Some(self.seen && !self.video.failure()));
                    }
                    Err(TryRecvError::Empty) => {
                        return (
                            newest,
                            (self.last_frame.elapsed() > Duration::from_secs(12)).then_some(false),
                        );
                    }
                },
            };
            if time > position {
                self.pending = Some((time, image));
                break;
            }
            self.seen = true;
            self.last_frame = Instant::now();
            newest = Some(image);
        }
        (newest, None)
    }
}

#[derive(Default)]
pub(super) struct Media {
    opening: Option<Job<Clip>>,
    clip: Option<Clip>,
    wave_job: Option<Job<Vec<f32>>>,
    peaks: Vec<f32>,
    frames: Option<Frames>,
    texture: Option<egui::TextureHandle>,
    audio: Option<Job<()>>,
    clock: Option<Clock>,
    volume: u8,
    video_due: Option<Instant>,
    audio_due: Option<Instant>,
    last_seek: Option<Instant>,
    video_error: bool,
    audio_error: bool,
    wave_error: bool,
    status: String,
}

impl Media {
    pub(super) fn open(&mut self, path: PathBuf) {
        self.close();
        self.status = "Opening local media…".into();
        self.opening = Some(backend::probe(path));
    }
    pub(super) fn close(&mut self) {
        // Dropping jobs cancels their child processes and drops all receivers.
        *self = Self::default();
    }
    pub(super) fn frame(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref()
    }
    pub(super) fn duration(&self) -> Option<u64> {
        self.clip.as_ref().map(|c| c.duration)
    }
    pub(super) fn waveform(&self) -> &[f32] {
        &self.peaks
    }
    pub(super) fn status(&self) -> &str {
        &self.status
    }
    pub(super) fn seek(&mut self) {
        self.frames = None;
        self.audio = None;
        self.clock = None;
        self.video_due = None;
        self.audio_due = None;
    }

    fn describe(&mut self) {
        let Some(clip) = &self.clip else { return };
        let mut info = vec![];
        if clip.video {
            info.push(if self.video_error {
                "Video unavailable"
            } else {
                "Video"
            });
        }
        if clip.audio {
            info.push(if !clip.has_player() {
                "Install ffplay for audio"
            } else if self.audio_error {
                "Audio unavailable"
            } else {
                "Audio"
            });
            info.push(if self.wave_job.is_some() {
                "Reading waveform…"
            } else if self.wave_error {
                "Waveform unavailable"
            } else if clip.duration > backend::MAX_WAVE_MS {
                "Waveform limit 12 h"
            } else {
                "Waveform ready"
            });
        }
        self.status = info.join(" · ");
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.opening.as_ref().and_then(|job| job.poll(15)) {
            self.opening = None;
            match result {
                Ok(clip) => {
                    if clip.audio && clip.duration <= backend::MAX_WAVE_MS {
                        self.wave_job = Some(clip.waveform());
                    }
                    self.clip = Some(clip);
                    self.describe();
                }
                Err(message) => self.status = message.into(),
            }
        }
        if let Some(result) = self.wave_job.as_ref().and_then(|job| job.poll(600)) {
            self.wave_job = None;
            match result {
                Ok(peaks) => self.peaks = peaks,
                Err(_) => self.wave_error = true,
            }
            self.describe();
        }
        if self.opening.is_some() || self.wave_job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(75));
        }
    }

    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        position_ms: u64,
        playing: bool,
        volume: f32,
    ) {
        self.poll_background(ctx);
        let Some(duration) = self.duration() else {
            return;
        };
        let now = Instant::now();
        let playing = playing && position_ms < duration;
        let position = position_ms.min(duration);
        let volume = (volume.clamp(0., 1.) * 100.).round() as u8;
        let restart = self
            .clock
            .as_ref()
            .is_none_or(|c| c.jump(position, playing, now));
        if restart {
            let moved = self.clock.as_ref().is_none_or(|c| c.playing == playing);
            self.seek();
            if moved {
                self.texture = None
            }
            // A slider can emit many positions in one second. Stop sound
            // immediately but wait for the user to settle before decoding.
            let scrubbing = moved
                && self
                    .last_seek
                    .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(100));
            let due = if scrubbing {
                now + Duration::from_millis(70)
            } else {
                now
            };
            self.last_seek = Some(now);
            self.video_due = Some(due);
            self.audio_due = Some(due);
            self.video_error = false;
            self.audio_error = false;
            self.describe();
        } else if playing && volume != self.volume {
            self.audio = None;
            self.audio_due = Some(now + Duration::from_millis(65));
            self.audio_error = false;
            self.describe();
        }
        self.clock = Some(Clock {
            position,
            playing,
            updated: now,
        });
        self.volume = volume;
        let clip = self.clip.as_ref().unwrap();
        if self.video_due.is_some_and(|due| now >= due) {
            self.video_due = None;
            if clip.video {
                let from = position.min(duration.saturating_sub(50));
                self.frames = Some(Frames {
                    video: clip.video(from, playing),
                    pending: None,
                    last_frame: now,
                    seen: false,
                });
            }
        }
        if self.audio_due.is_some_and(|due| now >= due) {
            self.audio_due = None;
            if playing && volume > 0 && clip.audio && clip.has_player() {
                self.audio = Some(clip.play_audio(position, volume));
            }
        }
        if let Some(result) = self
            .audio
            .as_ref()
            .and_then(|job| job.poll(duration / 1000 + 15))
        {
            self.audio = None;
            if result.is_err() {
                self.audio_error = true;
                self.describe()
            }
        }
        if let Some(frames) = &mut self.frames {
            let (image, done) = frames.ready(position);
            if let Some(image) = image {
                let filter = egui::TextureOptions::LINEAR;
                match self.texture.as_mut() {
                    Some(texture) => texture.set(image, filter),
                    None => {
                        self.texture = Some(ctx.load_texture("local-media-preview", image, filter))
                    }
                }
            }
            if let Some(success) = done {
                self.frames = None;
                if !success {
                    self.video_error = true;
                    self.describe()
                }
            }
        }
        if playing || self.video_due.is_some() || self.frames.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playhead_discontinuities() {
        let t = Instant::now();
        let mut c = Clock {
            position: 500,
            playing: false,
            updated: t,
        };
        assert!(!c.jump(500, false, t + Duration::from_secs(1)));
        assert!(c.jump(501, false, t));
        assert!(c.jump(500, true, t));
        c.playing = true;
        assert!(!c.jump(544, true, t + Duration::from_millis(42)));
        assert!(c.jump(480, true, t));
        assert!(c.jump(2700, true, t + Duration::from_millis(10)));
        assert!(c.jump(505, false, t));
    }

    #[test]
    fn silent_clock_does_not_invent_frames() {
        let ctx = egui::Context::default();
        let mut m = Media::default();
        m.update(&ctx, 42, true, 1.);
        assert!(m.frame().is_none() && m.duration().is_none() && m.waveform().is_empty());
        m.close();
        assert!(m.status().is_empty());
    }

    // This opt-in integration test exercises the real tools without playing
    // audio on a user's speakers. Supply a short local clip with both streams.
    #[test]
    #[ignore = "Needs local FFmpeg tools, SDL_AUDIODRIVER=dummy and SUBLOADER_TEST_MEDIA"]
    fn actual_clip_preview_audio_seek_and_close() {
        assert_eq!(std::env::var("SDL_AUDIODRIVER").as_deref(), Ok("dummy"));
        let path = PathBuf::from(std::env::var_os("SUBLOADER_TEST_MEDIA").unwrap());
        let ctx = egui::Context::default();
        let mut m = Media::default();
        let wait = |m: &mut Media, position, playing| {
            let start = Instant::now();
            loop {
                let elapsed = start.elapsed().as_millis() as u64;
                assert!(elapsed < 8000, "Playback timed out: {}", m.status());
                m.update(
                    &ctx,
                    position + if playing { elapsed } else { 0 },
                    playing,
                    0.5,
                );
                if m.frame().is_some()
                    && !m.waveform().is_empty()
                    && (if playing {
                        elapsed >= 350
                    } else {
                        m.frames.is_none()
                    })
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(12));
            }
        };
        m.open(path);
        wait(&mut m, 0, false);
        assert!(m.duration().unwrap() >= 2000);
        assert_eq!(m.frame().unwrap().size(), [640, 360]);
        assert!(m.waveform().contains(&1.0));
        assert!(m.audio.is_none());
        wait(&mut m, 100, true);
        assert!(
            m.audio.is_some() && !m.audio_error && !m.video_error,
            "{}",
            m.status()
        );
        wait(&mut m, 1000, false);
        assert!(m.audio.is_none());
        m.seek();
        wait(&mut m, 1200, true);
        assert!(m.audio.is_some() && !m.audio_error && !m.video_error);
        m.update(&ctx, 1600, true, 0.);
        assert!(m.audio.is_none());
        m.close();
        assert!(m.frame().is_none() && m.duration().is_none() && m.waveform().is_empty());
    }
}
