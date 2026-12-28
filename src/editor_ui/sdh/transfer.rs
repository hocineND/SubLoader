//! Transfer only reviewed annotations, never replace translated dialogue.
use super::super::{
    links::Link,
    offline::{self, Status},
};
use super::{detect, formatting, Annotation, Cue, Editor, Kind};
use eframe::egui::{self, Ui};
use std::ops::Range;

pub(super) struct Settings {
    flags: [bool; 9],
    pub(super) plan: Option<Plan>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            flags: [true, true, true, true, false, false, false, false, false],
            plan: None,
        }
    }
}
struct Choice {
    target: Range<usize>,
    source: Range<usize>,
    rows: Vec<Cue>,
    ids: Vec<Option<usize>>,
    enabled: bool,
    reason: &'static str,
}
pub(super) struct Plan {
    changes: Vec<Choice>,
    links: Vec<Link>,
    skipped: usize,
}

fn native(a: &Annotation) -> Option<usize> {
    a.assignment.unwrap_or(a.speaker)
}

impl Editor {
    fn transfer_plan(&mut self) -> Result<Plan, String> {
        self.commit()?;
        self.pause();
        let b = &self.reference.as_ref().ok_or("Add a reference first.")?.1;
        let a = &self.cues;
        self.sdh.ensure_tracks(a, b);
        let [assign, colour, position, italic, labels, sounds, music, language, timing] =
            self.sdh.transfer.flags;
        let fitted = if self.links.is_empty() && a.len() > 8 && b.len() > 8 {
            crate::time_fit::cascade(b, a, "auto", "", "1", "0", false, false).ok()
        } else {
            None
        };
        let projected = fitted.as_ref().map_or(a.as_slice(), |fit| &fit.cues);
        let groups = offline::match_rows(
            a,
            b,
            projected,
            &self.links,
            (
                self.metadata(true, 0..a.len()),
                self.metadata(false, 0..b.len()),
            ),
        )?;
        let mut plan = Plan {
            changes: vec![],
            links: self.links.clone(),
            skipped: 0,
        };
        for group in groups {
            let target = group.main;
            let source = group.other;
            if source.is_empty() {
                continue;
            }
            let j = source.start;
            let kind = self.sdh.other[j].kind();
            if target.is_empty() {
                if (kind == Kind::Sound && sounds) || (kind == Kind::Music && music) {
                    let cue = &b[j];
                    let collision = target
                        .start
                        .checked_sub(1)
                        .is_some_and(|i| a[i].end_ms > cue.start_ms)
                        || a.get(target.start).is_some_and(|c| c.start_ms < cue.end_ms);
                    if a[target.start.saturating_sub(1)..(target.start + 1).min(a.len())]
                        .iter()
                        .any(|c| {
                            c.text == cue.text && c.start_ms < cue.end_ms && c.end_ms > cue.start_ms
                        })
                    {
                        continue;
                    }
                    plan.changes.push(Choice {
                        target,
                        source,
                        rows: vec![cue.clone()],
                        ids: vec![None],
                        enabled: !collision,
                        reason: if collision {
                            "Review overlap"
                        } else {
                            "Add caption"
                        },
                    });
                } else if kind == Kind::Dialogue {
                    plan.skipped += 1
                }
                continue;
            }
            if kind != Kind::Dialogue
                || target
                    .clone()
                    .any(|i| self.sdh.main[i].kind() != Kind::Dialogue)
            {
                continue;
            }
            let mut review = group.state == Status::Review;
            let mut rows = if timing && !group.after.is_empty() {
                group.after
            } else {
                a[target.clone()].to_vec()
            };
            let same = rows.len() == source.len();
            let mixed = source.clone().any(|k| {
                native(&self.sdh.other[k]) != native(&self.sdh.other[j])
                    || self.sdh.other[k].kind() != kind
            });
            if (!same && mixed)
                || source
                    .clone()
                    .any(|k| self.sdh.other[k].kind() != Kind::Dialogue)
            {
                plan.skipped += 1;
                continue;
            }
            let mut ids = vec![];
            let mut changed = false;
            for (n, cue) in rows.iter_mut().enumerate() {
                let old = target.start + n.min(target.len() - 1);
                let k = if same { j + n } else { j };
                let raw = &b[k].text;
                let id = native(&self.sdh.other[k]);
                let previous = native(&self.sdh.main[old]);
                let d = detect::detect(raw);
                let target_label = detect::detect(&cue.text).speaker;
                let (ink, pos) = formatting::speaker_style(raw);
                let (prior, place) = formatting::speaker_style(&cue.text);
                let speaker = id.map(|v| &self.sdh.speakers[v]);
                let conflict = previous.is_some() && previous != id && id.is_some();
                let embedded = cue.text.to_ascii_lowercase().contains("<font");
                let take =
                    assign && previous.is_none() && id.is_some() && !embedded && place.is_none();
                ids.push(if take { id } else { None });
                changed |= take;
                review |= conflict
                    || !same
                    || raw.lines().filter(|l| l.trim().starts_with('-')).count() > 1;
                let use_color = colour && !conflict && prior.is_none() && !embedded;
                let use_position = position && !conflict && place.is_none();
                let color = use_color
                    .then(|| ink.or_else(|| speaker.map(|s| s.color)))
                    .flatten();
                let anchor = use_position
                    .then(|| pos.or_else(|| speaker.map(|s| s.position)))
                    .flatten();
                let mut prefix = String::new();
                if labels && target_label.is_none() {
                    if let Some(label) = d.speaker {
                        prefix.push_str(&format!("{label}: "));
                    }
                }
                if language && detect::language_indicator(&cue.text).is_none() {
                    if let Some(hint) = detect::language_indicator(raw) {
                        prefix.push_str(&format!("[{hint}] "));
                    }
                }
                let italics = italic
                    && raw.to_ascii_lowercase().contains("<i>")
                    && !cue.text.to_ascii_lowercase().contains("<i>");
                if color.is_none() && anchor.is_none() && prefix.is_empty() && !italics {
                    continue;
                }
                let trimmed = cue.text.trim_start_matches([
                    '\u{202b}', '\u{202a}', '\u{200f}', '\u{200e}', '\u{2067}', '\u{feff}',
                ]);
                let (existing, body) = formatting::prefix(trimmed);
                let marks = &cue.text[..cue.text.len() - trimmed.len()];
                let mut text = format!("{marks}{prefix}{body}");
                if italics {
                    text = format!("<i>{text}</i>")
                }
                if let Some(c) = color {
                    text = format!(
                        "<font color=\"#{:02X}{:02X}{:02X}\">{text}</font>",
                        c.r(),
                        c.g(),
                        c.b()
                    )
                }
                if let Some(p) = existing.or(anchor) {
                    text = format!(r"{{\an{p}}}{text}")
                }
                cue.text = text;
            }
            if changed || rows != a[target.clone()] {
                plan.changes.push(Choice {
                    target,
                    source,
                    rows,
                    ids,
                    enabled: !review,
                    reason: if review {
                        "Review"
                    } else if group.state == Status::Manual {
                        "Manual match"
                    } else {
                        "Matched"
                    },
                });
            }
        }
        Ok(plan)
    }

    fn apply_transfer(&mut self, plan: Plan) -> Result<(), String> {
        if self.dirty || self.links != plan.links {
            return Err("Tracks changed. Review the transfer again.".into());
        }
        let mut rows = vec![];
        let mut annotations = vec![];
        let mut ranges = vec![0..0; self.cues.len()];
        let mut cursor = 0;
        let mut focus = None;
        for c in plan.changes.into_iter().filter(|c| c.enabled) {
            for i in cursor..c.target.start {
                ranges[i] = rows.len()..rows.len() + 1;
                rows.push(self.cues[i].clone());
                annotations.push(self.sdh.main[i]);
            }
            let start = rows.len();
            focus.get_or_insert(start);
            for (n, (cue, id)) in c.rows.into_iter().zip(c.ids).enumerate() {
                let mut ann = self.sdh.analyze(&cue);
                if !c.target.is_empty() {
                    let prev = self.sdh.main[c.target.start + n.min(c.target.len() - 1)];
                    ann.embedded = true;
                    ann.correction = prev.correction;
                    ann.assignment = id.map(Some).or(prev.assignment).or(Some(prev.speaker));
                }
                annotations.push(ann);
                rows.push(cue);
            }
            for i in c.target.clone() {
                ranges[i] = start..rows.len()
            }
            cursor = c.target.end;
        }
        for i in cursor..self.cues.len() {
            ranges[i] = rows.len()..rows.len() + 1;
            rows.push(self.cues[i].clone());
            annotations.push(self.sdh.main[i]);
        }
        let mut links = plan.links;
        for l in &mut links {
            let first = ranges[l.main[0]].start;
            let last = ranges[*l.main.last().unwrap()].end;
            l.main = (first..last).collect();
        }
        self.commit_transfer(
            rows,
            annotations,
            links,
            focus.ok_or("Select a change first.")?,
        )?;
        self.sdh.export_styles = true;
        Ok(())
    }

    pub(super) fn transfer_panel(&mut self, ui: &mut Ui, status: &mut String) {
        if !self.session.dual_open || self.reference.is_none() {
            ui.label("Drop a second subtitle to transfer its SDH to the editable track.");
            return;
        }
        ui.strong("Locked reference → Editable");
        if let Some(mut plan) = self.sdh.transfer.plan.take() {
            if plan.changes.is_empty() {
                ui.weak("No changes to transfer. Check matches or select additional options.");
            }
            let n = plan.changes.iter().filter(|c| c.enabled).count();
            let mut apply = false;
            let mut back = false;
            ui.horizontal_wrapped(|ui| {
                apply = ui
                    .add_enabled(n > 0, egui::Button::new(format!("Apply {n}")))
                    .clicked();
                back = ui.button("Back").clicked();
                ui.weak(format!(
                    "{} changes · {} unmatched or mixed groups skipped",
                    plan.changes.len(),
                    plan.skipped
                ));
            });
            if apply {
                *status = self
                    .apply_transfer(plan)
                    .err()
                    .unwrap_or_else(|| "SDH applied to editable copy · Undo to revert".into());
                return;
            }
            if back {
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("transfer-review")
                .max_height(ui.available_height().clamp(88., 320.))
                .show_rows(ui, 54., plan.changes.len(), |ui, range| {
                    for i in range {
                        let c = &mut plan.changes[i];
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                ui.checkbox(
                                    &mut c.enabled,
                                    format!("{} · #{}", c.reason, c.source.start + 1),
                                );
                                if !c.target.is_empty()
                                    && ui
                                        .small_button(format!("→ #{}", c.target.start + 1))
                                        .clicked()
                                    && !self.dirty
                                {
                                    self.select(c.target.start);
                                    self.cue_seek();
                                }
                            });
                            let text = c
                                .rows
                                .iter()
                                .map(|r| {
                                    format!(
                                        "{} – {}  {}",
                                        crate::subtitle_text::format_time(r.start_ms),
                                        crate::subtitle_text::format_time(r.end_ms),
                                        r.text
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            let source_text = self
                                .reference
                                .as_ref()
                                .and_then(|(_, b)| b.get(c.source.clone()))
                                .unwrap_or_default()
                                .iter()
                                .map(|r| r.text.as_str())
                                .collect::<Vec<_>>()
                                .join("\n");
                            let original = self
                                .cues
                                .get(c.target.clone())
                                .unwrap_or_default()
                                .iter()
                                .map(|c| c.text.as_str())
                                .collect::<Vec<_>>()
                                .join("\n");
                            ui.add(egui::Label::new(text.replace('\n', " ")).truncate())
                                .on_hover_text(format!(
                                    "Reference\n{source_text}\nBefore\n{original}\nAfter\n{text}"
                                ));
                        });
                    }
                });
            self.sdh.transfer.plan = Some(plan);
        } else {
            ui.horizontal_wrapped(|ui| {
                for (f, l) in self.sdh.transfer.flags.iter_mut().zip([
                    "Speakers",
                    "Colours",
                    "Positions",
                    "Italics",
                    "Speaker labels",
                    "Sound effects",
                    "Music",
                    "Language cues",
                    "Timing",
                ]) {
                    ui.checkbox(f, l);
                }
            });
            ui.weak("Keep existing styles. Added captions stay in the source language. Use Swap to reverse direction.");
            if ui.button("Review transfer").clicked() {
                match self.transfer_plan() {
                    Ok(plan) => self.sdh.transfer.plan = Some(plan),
                    Err(e) => *status = e,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cue(n: u64, s: &str) -> Cue {
        Cue {
            start_ms: n * 2000,
            end_ms: n * 2000 + 1400,
            text: s.into(),
        }
    }
    fn fixture() -> Editor {
        let mut e = Editor::new(
            vec![cue(1, "أهلاً"), cue(3, "وداعًا")],
            "Sample".into(),
            "AR".into(),
            "".into(),
            Some((
                "EN".into(),
                vec![
                    cue(
                        1,
                        r##"{\an7}<font color="#112233"><i>ANN [IN ENGLISH]: Hello</i></font>"##,
                    ),
                    cue(2, "[Door slams]"),
                    cue(3, "Bye"),
                ],
            )),
            0,
        )
        .unwrap();
        e.sdh.open = true;
        e.links = vec![
            Link {
                shared_reference: false,
                main: vec![0],
                other: vec![0],
                before: None,
            },
            Link {
                shared_reference: false,
                main: vec![1],
                other: vec![2],
                before: None,
            },
        ];
        e
    }
    #[test]
    fn transfer_review_history_and_reference() {
        let mut e = fixture();
        let before = e.cues.clone();
        let reference = e.reference_snapshot();
        e.sdh.transfer.flags[5] = true;
        let p = e.transfer_plan().unwrap();
        assert_eq!(e.cues, before);
        assert_eq!(p.changes.len(), 2);
        e.apply_transfer(p).unwrap();
        assert_eq!(e.cues.len(), 3);
        assert_eq!(formatting::plain(&e.cues[0].text), "أهلاً");
        assert_eq!(e.cues[1].text, "[Door slams]");
        assert_eq!(e.links[1].main, vec![2]);
        let ass = e.styled_ass(false).unwrap();
        for tag in [r"\an7", r"\1c&H332211&", r"\i1", r"\i0"] {
            assert!(ass.contains(tag), "{tag}")
        }
        assert!(!ass.contains("Hello"));
        let result = e.cues.clone();
        e.undo();
        assert_eq!(e.cues, before);
        assert_eq!(e.links[1].main, vec![1]);
        e.redo();
        assert_eq!(e.cues, result);
        assert_eq!(e.reference_snapshot(), reference);
    }
    #[test]
    fn position_only_does_not_copy_other_styles() {
        let mut e = fixture();
        e.sdh.transfer.flags = [false, false, true, false, false, false, false, false, false];
        let p = e.transfer_plan().unwrap();
        e.apply_transfer(p).unwrap();
        assert_eq!(e.cues[0].text, "{\\an7}أهلاً");
        let output = e.styled_ass(false).unwrap();
        assert!(!output.contains("332211") && !output.contains("\\i1"));
        assert_eq!(e.cues.len(), 2);
    }
    #[test]
    fn markers_and_multilingual_labels() {
        let raw = "\u{202b}{\\an8}نعم\u{202c}";
        assert_eq!(formatting::speaker_style(raw).1, Some(8));
        assert!(!formatting::plain(raw).contains('{'));
        for (raw, speaker) in [
            ("GIRL [IN ENGLISH]: Yes", "GIRL"),
            ("[girl in English] Yes", "girl"),
            ("MANN: (AUF DEUTSCH)\nJa.", "MANN"),
        ] {
            assert_eq!(detect::detect(raw).speaker.as_deref(), Some(speaker));
            assert!(detect::language_indicator(raw).is_some());
        }
        assert_eq!(detect::detect("(MECHANISCHES RATTERN)").kind, Kind::Sound);
    }
}
