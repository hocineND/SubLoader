//! Only a strong video filename match may request this background preview.
//! A proposal follows the same Apply/Discard path as a manual Smart Sync.
use super::{session::Proposal, Editor};
use crate::dual_subtitles::{Review, Timing};
use eframe::egui;
impl Editor {
    pub(crate) fn reference_code(&self) -> Option<&str> {
        self.reference.as_ref().map(|(lang, _)| lang.as_str())
    }
    pub(crate) fn set_title(&mut self, title: String) {
        self.title = title;
    }
    pub(crate) fn generated(&mut self) {
        self.unsaved_translation = true;
    }
    pub(crate) fn preview_video(&mut self, ctx: &egui::Context) {
        if self.busy() || !self.links.is_empty() {
            return;
        }
        let Some((_, fixed)) = self.reference_snapshot() else {
            return;
        };
        let moving = self.cues.clone();
        let wake = ctx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.session.pending = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                let review = Review::evaluate(
                    fixed,
                    moving,
                    Timing {
                        bottom_reference: true,
                        tolerance: 200,
                        match_endings: true,
                    },
                    None,
                    None,
                )?;
                if !review.strong_correction() {
                    return Err(if review.baseline.overlap() >= 90. {
                        "The tracks already overlap closely. Check playback before export."
                    } else {
                        "Check the timing manually. No automatic shift was applied."
                    }
                    .to_owned());
                }
                let [corrected, _] = review.tracks(true);
                if corrected.len() != review.original_moving.len()
                    || corrected
                        .iter()
                        .zip(&review.original_moving)
                        .any(|(a, b)| a.text != b.text)
                {
                    return Err("Unable to preview timing without changing dialogue.".into());
                }
                let mut preview = Proposal::new(
                    &review.original_moving,
                    corrected.to_vec(),
                    "Auto-aligned for preview. Confirm the timing before export.".into(),
                )?;
                preview.timing = true;
                Ok(preview)
            })();
            let _ = tx.send(result);
            wake.request_repaint();
        });
    }
}
