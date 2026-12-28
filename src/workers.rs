//! On-demand workers. No permanent threads or asynchronous runtime.
use crate::{
    model::Subtitle,
    providers::{download, search_all},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
};
pub(crate) struct SearchOutput {
    pub rows: Vec<Subtitle>,
    pub warning: String,
    pub video_pair: Option<[usize; 2]>,
}
pub(crate) type SearchResult = Result<SearchOutput, String>;
pub(crate) struct DownloadResult {
    pub generation: u64,
    pub tracks: Vec<(String, Vec<PathBuf>)>,
    pub files: Vec<Vec<PathBuf>>,
    pub pair: bool,
    pub feedback: crate::feedback::Feedback,
}
pub(crate) struct SearchJob {
    pub local: Option<PathBuf>,
    pub year: String,
    pub imdb: Option<String>,
    pub media: crate::model::Media,
    pub subdl: String,
    pub os: String,
    pub ss: String,
    pub index: Option<PathBuf>,
    pub title: String,
    pub language: String,
    pub season: String,
    pub episode: String,
}
#[derive(Clone)]
pub(crate) struct DownloadJob {
    pub context: crate::inventory::Context,
    pub title: String,
    pub cancel: Arc<AtomicBool>,
    pub generation: u64,
    pub subtitle: Subtitle,
    pub second: Option<Subtitle>,
    pub folder: PathBuf,
    pub provider_key: String,
    pub blob: Option<PathBuf>,
    pub extract_archives: bool,
}
fn spawn<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
    wake: impl FnOnce() + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
        wake();
    });
    rx
}
// Leaving a search drops its receiver. Allow an HTTP request already in
// progress to finish, but stop before sending subsequent pages or languages.
pub(crate) struct PendingQuery<T> {
    rx: Receiver<T>,
    cancel: Arc<AtomicBool>,
}

impl<T: Send + 'static> PendingQuery<T> {
    pub fn start(
        job: impl FnOnce(&AtomicBool) -> T + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let rx = spawn(move || job(&flag), wake);
        Self { rx, cancel }
    }

    pub fn try_recv(&self) -> Result<T, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

impl<T> Drop for PendingQuery<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub(crate) fn search(
    job: SearchJob,
    video: Option<crate::video::Video>,
    wake: impl FnOnce() + Send + 'static,
) -> PendingQuery<SearchResult> {
    PendingQuery::start(
        move |cancel| {
            let (mut rows, warning) = search_all(
                job.ss.trim(),
                job.local,
                &job.year,
                job.media,
                job.imdb.as_deref(),
                job.subdl.trim(),
                job.os.trim(),
                job.index,
                job.title.trim(),
                &job.language,
                &job.season,
                &job.episode,
                cancel,
            )?;
            // Release identifiers stay local. Decide uniqueness against the full result set
            // before a display filter could hide a second candidate.
            let video_pair = video.as_ref().and_then(|v| {
                crate::video_match::rank(v, &mut rows);
                let codes = crate::search_ui::language_codes(&job.language);
                if codes.len() != 2 {
                    return None;
                }
                let pair =
                    crate::video_match::suggested(v, &rows, &(0..rows.len()).collect::<Vec<_>>())?;
                pair.iter()
                    .all(|&i| codes.contains(&rows[i].language.as_str()))
                    .then_some(pair)
            });
            Ok(SearchOutput {
                rows,
                warning,
                video_pair,
            })
        },
        wake,
    )
}
fn collect_downloads(
    generation: u64,
    first: Subtitle,
    second: Option<Subtitle>,
    mut save_one: impl FnMut(Subtitle) -> Result<crate::storage::Saved, String>,
) -> DownloadResult {
    let pair = second.is_some();
    let mut tracks = Vec::new();
    let mut files = Vec::new();
    let mut successes = Vec::new();
    let mut errors = Vec::new();
    for sub in std::iter::once(first).chain(second) {
        let language = sub.language.clone();
        let label = crate::language::name(&language);
        match save_one(sub) {
            Ok(saved) => {
                successes.push(if pair {
                    format!("{label} · {}", saved.message)
                } else {
                    saved.message
                });
                files.push(saved.files);
                tracks.push((language, saved.tracks));
            }
            Err(error) => {
                files.push(vec![]);
                errors.push(format!("{label} · {error}"));
            }
        }
    }
    use crate::feedback::Feedback;
    let feedback = if errors.is_empty() {
        Feedback::Success(successes.join("\n"))
    } else if successes.is_empty() {
        Feedback::Error(errors.join("\n"))
    } else {
        Feedback::Partial(format!("{}\n{}", successes.join("\n"), errors.join("\n")))
    };
    DownloadResult {
        generation,
        tracks,
        files,
        pair,
        feedback,
    }
}
pub(crate) fn save(job: DownloadJob, wake: impl FnOnce() + Send + 'static) -> Receiver<DownloadResult> {
    spawn(
        move || {
            let DownloadJob {
                title,
                context,
                cancel,
                generation,
                subtitle,
                second,
                folder,
                provider_key,
                blob,
                extract_archives,
            } = job;
            collect_downloads(generation, subtitle, second, |sub| {
                std::fs::create_dir_all(&folder)
                    .map_err(|e| format!("Cannot create subtitle folder: {e}"))?;
                let mut saved = download(
                    sub.clone(),
                    folder.clone(),
                    provider_key.trim(),
                    blob.clone(),
                    extract_archives,
                    &cancel,
                )?;
                if let Err(e) = crate::inventory::capture(&title, &context, &sub, &saved) {
                    saved
                        .message
                        .push_str(&format!(" · Library metadata unavailable ({e})"));
                }
                Ok(saved)
            })
        },
        wake,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_failed_track_preserves_the_other_download() {
        let sub = |lang: &str| {
            serde_json::from_value(serde_json::json!({"language":lang,"release_name":"Example"})).unwrap()
        };
        let result = collect_downloads(17, sub("DE"), Some(sub("AR")), |s| {
            if s.language == "DE" {
                return Err("offline".to_owned());
            }
            Ok(crate::storage::Saved {
                origins: vec![],
                message: "Saved".to_owned(),
                tracks: vec!["ar.srt".into()],
                files: vec!["ar.srt".into()],
            })
        });
        assert!(matches!(result.feedback, crate::feedback::Feedback::Partial(_)));
        assert_eq!(result.generation, 17);
        assert!(result.pair);
        assert_eq!(
            result.tracks,
            vec![("AR".to_owned(), vec![PathBuf::from("ar.srt")])]
        );
    }
    #[test]
    fn dropping_a_search_signals_the_worker() {
        let pending = PendingQuery::start(|_| (), || {});
        let flag = pending.cancel.clone();
        assert!(!flag.load(Ordering::Acquire));
        drop(pending);
        assert!(flag.load(Ordering::Acquire));
    }

    #[test]
    fn worker_delivers_event() {
        let rx = spawn(|| Ok::<_, String>("done".to_owned()), || {});
        assert!(matches!(rx.recv_timeout(std::time::Duration::from_secs(2)),Ok(Ok(s)) if s=="done"));
    }
}
