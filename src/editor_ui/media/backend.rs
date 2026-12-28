//! Local demux and decoding. Every external command runs on a worker, with
//! a private pipe, bounded output and a cancellation handle held by its owner.
use eframe::egui;
use std::{
    env,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
const STOPPED: &str = "Media worker stopped.";
const MISSING: &str =
    "Install FFmpeg and ffprobe on PATH for media preview. Silent clock available.";
const UNSUPPORTED: &str = "Unsupported media or missing duration. Silent clock available.";
const DECODE: &str = "Could not decode this stream.";
const LOCAL: &str = "Choose a regular local video or audio file.";
// Exclude playlist and script demuxers. No shell, network protocols, or
// filenames supplied by embedded streams are passed to an external player.
const DEMUXERS: &str =
    "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,asf,flac,ogg,wav,mp3,aac,flv";
const W: usize = 640;
const H: usize = 360;
const FPS: u64 = 24;
const SAMPLE_RATE: u64 = 4000;
const MAX_PEAKS: u64 = 120_000;
pub(super) const MAX_WAVE_MS: u64 = 12 * 60 * 60 * 1000;

#[derive(Default)]
struct Processes {
    stopped: bool,
    children: Vec<Child>,
}
impl Processes {
    fn stop(&mut self) {
        self.stopped = true;
        for child in &mut self.children {
            let _ = child.kill();
        }
    }
}
impl Drop for Processes {
    fn drop(&mut self) {
        self.stop();
        for child in &mut self.children {
            let _ = child.wait();
        }
    }
}

#[derive(Clone, Default)]
struct Group(Arc<Mutex<Processes>>);
impl Group {
    fn launch(&self, cmd: &mut Command) -> Result<Option<ChildStdout>> {
        if self.0.lock().unwrap().stopped {
            return Err(STOPPED);
        }
        // A slow process launch must never hold the editor's cancellation lock.
        let mut child = cmd.spawn().map_err(|_| DECODE)?;
        let out = child.stdout.take();
        let mut running = self.0.lock().unwrap();
        if running.stopped {
            drop(running);
            let _ = child.kill();
            let _ = child.wait();
            return Err(STOPPED);
        }
        running.children.push(child);
        Ok(out)
    }
    fn pipe(&self, cmd: &mut Command) -> Result<ChildStdout> {
        self.launch(cmd.stdout(Stdio::piped()))?.ok_or(DECODE)
    }
    fn finish(&self) -> Result<()> {
        loop {
            let mut running = self.0.lock().unwrap();
            if running.stopped {
                return Err(STOPPED);
            }
            let mut done = true;
            for child in &mut running.children {
                match child.try_wait().map_err(|_| DECODE)? {
                    Some(status) if !status.success() => return Err(DECODE),
                    Some(_) => (),
                    None => done = false,
                }
            }
            if done {
                return Ok(());
            }
            drop(running);
            thread::sleep(Duration::from_millis(12));
        }
    }
    fn stop(&self) {
        let retired = {
            let mut state = self.0.lock().unwrap();
            state.stop();
            std::mem::take(&mut state.children)
        };
        // Reap the terminated handles before returning from close, even if
        // the application exits before the worker gets its next timeslice.
        for mut child in retired {
            let _ = child.wait();
        }
    }
}

pub(super) struct Job<T> {
    group: Group,
    done: Receiver<Result<T>>,
    started: Instant,
}
impl<T: Send + 'static> Job<T> {
    fn run(work: impl FnOnce(&Group) -> Result<T> + Send + 'static) -> Self {
        let group = Group::default();
        let owner = group.clone();
        let (tx, done) = mpsc::sync_channel(1);
        // A failed worker creation disconnects the channel and is reported
        // through the same status path as an early decoder exit.
        let _ = thread::Builder::new()
            .name("subtitle-media".into())
            .spawn(move || {
                let result = work(&owner).and_then(|v| {
                    owner.finish()?;
                    Ok(v)
                });
                if result.is_err() {
                    owner.stop()
                }
                let _ = tx.send(result);
            });
        Self {
            group,
            done,
            started: Instant::now(),
        }
    }
    pub(super) fn poll(&self, seconds: u64) -> Option<Result<T>> {
        match self.done.try_recv() {
            Ok(value) => Some(value),
            Err(TryRecvError::Disconnected) => Some(Err(STOPPED)),
            Err(TryRecvError::Empty) if self.started.elapsed() >= Duration::from_secs(seconds) => {
                Some(Err("Media operation timed out."))
            }
            Err(TryRecvError::Empty) => None,
        }
    }
}
impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.group.stop()
    }
}

#[cfg(windows)]
fn local(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    // Reject UNC paths and mapped network shares, including local-looking
    // symlinks whose canonical targets would leave the machine.
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
        return false;
    };
    let root = [u16::from(drive), 58, 92, 0];
    // SAFETY: root is a valid, NUL-terminated drive root for this call.
    path.is_absolute() && matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6)
}
#[cfg(not(windows))]
fn local(path: &Path) -> bool {
    path.is_absolute() && !path.as_os_str().as_encoded_bytes().starts_with(b"//")
}

fn file(path: &Path) -> Option<PathBuf> {
    if !local(path) {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    (local(&canonical) && canonical.is_file()).then_some(canonical)
}

fn tool(name: &str) -> Option<PathBuf> {
    let exe = format!("{name}{}", env::consts::EXE_SUFFIX);
    let sibling = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let path = env::var_os("PATH").unwrap_or_default();
    sibling
        .into_iter()
        .chain(env::split_paths(&path))
        .filter(|dir| local(dir))
        .find_map(|dir| file(&dir.join(&exe)))
}

fn program(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("FFREPORT")
        .args(["-hide_banner", "-v", "error"]);
    cmd
}

fn input(cmd: &mut Command, path: &Path) {
    cmd.args([
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        DEMUXERS,
        "-i",
    ])
    .arg(path);
}

#[derive(Clone)]
pub(super) struct Clip {
    path: PathBuf,
    decoder: PathBuf,
    player: Option<PathBuf>,
    pub duration: u64,
    pub video: bool,
    pub audio: bool,
}

fn metadata(data: &[u8]) -> Result<(u64, bool, bool)> {
    let info: serde_json::Value = serde_json::from_slice(data).map_err(|_| UNSUPPORTED)?;
    let streams = info["streams"].as_array().ok_or(UNSUPPORTED)?;
    let audio = streams.iter().any(|s| s["codec_type"] == "audio");
    let video = streams
        .iter()
        .any(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
    let duration = |field: &serde_json::Value| {
        field
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|s| s.is_finite() && *s > 0.0)
    };
    let seconds = duration(&info["format"]["duration"])
        .or_else(|| {
            streams
                .iter()
                .filter_map(|s| duration(&s["duration"]))
                .max_by(f64::total_cmp)
        })
        .ok_or(UNSUPPORTED)?;
    let ms = (seconds * 1000.).round() as u64;
    if !(1..3_600_000_000).contains(&ms) || (!audio && !video) {
        return Err(UNSUPPORTED);
    }
    Ok((ms, video, audio))
}

pub(super) fn probe(path: PathBuf) -> Job<Clip> {
    Job::run(move |g| {
        let path = file(&path).ok_or(LOCAL)?;
        let decoder = tool("ffmpeg").ok_or(MISSING)?;
        let player = tool("ffplay");
        let mut cmd = program(&tool("ffprobe").ok_or(MISSING)?);
        cmd.args([
            "-show_entries",
            "format=duration:stream=codec_type,duration:stream_disposition=attached_pic",
            "-of",
            "json",
        ]);
        input(&mut cmd, &path);
        let mut data = Vec::new();
        const LIMIT: u64 = 256 * 1024;
        g.pipe(&mut cmd)?
            .take(LIMIT + 1)
            .read_to_end(&mut data)
            .map_err(|_| UNSUPPORTED)?;
        if data.len() as u64 > LIMIT {
            return Err(UNSUPPORTED);
        }
        let (duration, video, audio) = metadata(&data)?;
        Ok(Clip {
            path,
            decoder,
            player,
            duration,
            video,
            audio,
        })
    })
}

// Stream signed 16-bit mono samples into at most MAX_PEAKS bins. The final
// timeline has fixed size even if the decoder or metadata reports extra data.
fn peaks(reader: impl Read, ms: u64) -> Result<Vec<f32>> {
    if !(1..=MAX_WAVE_MS).contains(&ms) {
        return Err(DECODE);
    }
    let sample_count = ms * SAMPLE_RATE / 1000;
    let bins = ms.div_ceil(25).min(MAX_PEAKS);
    let mut wave = vec![0f32; bins as usize];
    let mut peak = 0f32;
    let mut samples = 0u64;
    let mut reader = BufReader::new(reader);
    let mut buf = [0u8; 32 * 1024];
    let mut carry = 0;
    loop {
        let n = reader.read(&mut buf[carry..]).map_err(|_| DECODE)?;
        if n == 0 {
            break;
        }
        let len = n + carry;
        for pair in buf[..len].chunks_exact(2) {
            if samples >= sample_count + SAMPLE_RATE {
                return Err(DECODE);
            }
            let v = i16::from_le_bytes([pair[0], pair[1]]).unsigned_abs() as f32;
            if samples < sample_count {
                let bin = (samples * bins / sample_count) as usize;
                wave[bin] = wave[bin].max(v);
                peak = peak.max(v);
            }
            samples += 1;
        }
        carry = len % 2;
        if carry != 0 {
            buf[0] = buf[len - 1]
        }
    }
    if samples == 0 || carry != 0 {
        return Err(DECODE);
    }
    if peak > 0. {
        for value in &mut wave {
            *value /= peak
        }
    }
    Ok(wave)
}

pub(super) type Frame = (u64, egui::ColorImage);
pub(super) struct Video {
    _decoder: Job<()>,
    pub frames: Receiver<Frame>,
}
impl Video {
    pub fn failure(&self) -> bool {
        self._decoder.poll(u64::MAX).is_some_and(|r| r.is_err())
    }
}

impl Clip {
    fn decoder(&self, offset: u64) -> Command {
        let mut cmd = program(&self.decoder);
        cmd.args(["-nostdin", "-threads", "2", "-filter_threads", "1"]);
        if offset > 0 {
            cmd.arg("-ss")
                .arg(format!("{}.{:03}", offset / 1000, offset % 1000));
        }
        input(&mut cmd, &self.path);
        cmd
    }
    pub fn has_player(&self) -> bool {
        self.player.is_some()
    }
    pub fn waveform(&self) -> Job<Vec<f32>> {
        let clip = self.clone();
        Job::run(move |g| {
            let mut cmd = clip.decoder(0);
            cmd.args([
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-ac",
                "1",
                "-af",
                "aresample=4000:async=1:first_pts=0",
                "-ar",
                "4000",
                "-f",
                "s16le",
                "pipe:1",
            ]);
            peaks(g.pipe(&mut cmd)?, clip.duration)
        })
    }
    pub fn play_audio(&self, offset: u64, volume: u8) -> Job<()> {
        let clip = self.clone();
        Job::run(move |g| {
            let player = clip.player.as_ref().ok_or("ffplay is missing.")?;
            // Decode from the same precise seek position as the video. The
            // player sees only raw PCM on stdin and never opens a media URL.
            let mut decode = clip.decoder(offset);
            decode.args([
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-ac",
                "2",
                "-af",
                "aresample=48000:async=1:first_pts=0",
                "-ar",
                "48000",
                "-f",
                "s16le",
                "pipe:1",
            ]);
            let pcm = g.pipe(&mut decode)?;
            let mut play = program(player);
            play.stdin(Stdio::from(pcm))
                .args(["-nodisp", "-autoexit", "-vn", "-sn", "-volume"])
                .arg(volume.min(100).to_string())
                .args([
                    "-probesize",
                    "32",
                    "-analyzeduration",
                    "0",
                    "-protocol_whitelist",
                    "pipe",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ch_layout",
                    "stereo",
                    "-i",
                    "pipe:0",
                ]);
            g.launch(&mut play)?;
            Ok(())
        })
    }
    pub fn video(&self, offset: u64, playing: bool) -> Video {
        let (tx, frames) = mpsc::sync_channel(2);
        let clip = self.clone();
        let decoder = Job::run(move |g| {
            let mut cmd = clip.decoder(offset);
            let scale="scale=640:360:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=640:360:(ow-iw)/2:(oh-ih)/2,setsar=1";
            let filter = if playing {
                format!("fps={FPS},{scale}")
            } else {
                cmd.args(["-frames:v", "1"]);
                scale.to_owned()
            };
            cmd.args(["-map", "0:V:0", "-an", "-sn", "-dn", "-vf"])
                .arg(filter)
                .args([
                    "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
                ]);
            let mut raw = g.pipe(&mut cmd)?;
            let mut pixels = vec![0; W * H * 3];
            let mut frame = 0u64;
            loop {
                if raw.read(&mut pixels[..1]).map_err(|_| DECODE)? == 0 {
                    break;
                }
                raw.read_exact(&mut pixels[1..]).map_err(|_| DECODE)?;
                let image = egui::ColorImage::from_rgb([W, H], &pixels);
                tx.send((offset + frame * 1000 / FPS, image))
                    .map_err(|_| STOPPED)?;
                frame += 1;
            }
            if frame == 0 {
                return Err(DECODE);
            }
            Ok(())
        });
        Video {
            _decoder: decoder,
            frames,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_waveform_handles_odd_reads_silence_and_negative_peaks() {
        struct Odd<'a>(&'a [u8]);
        impl Read for Odd<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let size = buf.len().min(7);
                self.0.read(&mut buf[..size])
            }
        }
        let mut data = vec![0u8; 400];
        data[8..10].copy_from_slice(&i16::MIN.to_le_bytes());
        data[210..212].copy_from_slice(&16384i16.to_le_bytes());
        assert_eq!(peaks(Odd(&data), 50).unwrap(), [1., 0.5]);
        assert_eq!(peaks(&[0, 0][..], 25).unwrap(), [0.]);
        assert_eq!(
            peaks(&[0, 0][..], MAX_WAVE_MS).unwrap().len(),
            MAX_PEAKS as usize
        );
        assert!(peaks(&[1, 2, 3][..], 25).is_err());
        assert!(peaks(&[1, 2][..], MAX_WAVE_MS + 1).is_err());
    }
    #[test]
    fn metadata_skips_embedded_cover_and_invalid_durations() {
        let audio=br#"{"streams":[{"codec_type":"video","disposition":{"attached_pic":1}},{"codec_type":"audio","duration":"12.25"}],"format":{"duration":"N/A"}}"#;
        assert_eq!(metadata(audio), Ok((12250, false, true)));
        let movie=br#"{"streams":[{"codec_type":"video"},{"codec_type":"audio"}],"format":{"duration":"42.56789"}}"#;
        assert_eq!(metadata(movie), Ok((42568, true, true)));
        for data in [
            r#"{"streams":[],"format":{"duration":"3"}}"#,
            r#"{"streams":[{"codec_type":"audio"}],"format":{"duration":"-5"}}"#,
            r#"{"streams":[{"codec_type":"audio"}],"format":{"duration":"NaN"}}"#,
        ] {
            assert!(metadata(data.as_bytes()).is_err())
        }
    }
    #[test]
    fn rejects_urls_and_untrusted_locations() {
        for value in [
            "https://example.invalid/media.mp4",
            "file:/tmp/movie.mkv",
            "pipe:0",
            "../film.wav",
            "//server/share/test.mp4",
            r"\\server\share\movie.mp4",
        ] {
            assert!(!local(Path::new(value)));
        }
        for playlist in ["concat", "hls", "dash", "image2"] {
            assert!(!DEMUXERS.split(',').any(|format| format == playlist))
        }
    }
    #[test]
    fn cancelled_job_cannot_start_a_child() {
        let group = Group::default();
        group.stop();
        assert_eq!(
            group
                .launch(&mut Command::new("not-a-real-executable"))
                .unwrap_err(),
            STOPPED
        );
    }
}
