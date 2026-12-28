//! Hearing-impaired captions are annotations on the two original timelines.
//! Never write the reference, invent missing dialogue or re-run detection
//! on every frame. Only an explicit, reviewed edit changes subtitle text.
mod detect;
mod export;
#[cfg(test)]
mod journey;
mod panel;
#[cfg(test)]
mod tests;
mod transfer;
use super::{formatting, session::Proposal, Cue, Editor};
pub(super) use detect::Kind;
use eframe::egui::Color32;
use std::collections::HashMap;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Detect,
    #[default]
    Speakers,
    Cleanup,
    Transfer,
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sounds {
    #[default]
    Show,
    Dim,
    Hide,
}
struct Speaker {
    name: String,
    color: Color32,
    position: u8,
}

#[derive(Clone, Copy)]
pub(super) struct Annotation {
    embedded: bool,
    detected: Kind,
    correction: Option<Kind>,
    speaker: Option<usize>,
    // Some(None) explicitly clears an inferred speaker.
    assignment: Option<Option<usize>>,
}
impl Annotation {
    fn kind(&self) -> Kind {
        self.correction.unwrap_or(self.detected)
    }
}

pub(super) struct State {
    pub open: bool,
    pub export_styles: bool,
    tab: Tab,
    transfer: transfer::Settings,
    main: Vec<Annotation>,
    other: Vec<Annotation>,
    speakers: Vec<Speaker>,
    names: HashMap<String, usize>,
    styles: HashMap<(Option<Color32>, Option<u8>), usize>,
    both: bool,
    pub dialogue_sync: bool,
    sounds: Sounds,
    remove_sound: bool,
    remove_music: bool,
    remove_labels: bool,
    new_speaker: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            export_styles: false,
            tab: Tab::Speakers,
            transfer: Default::default(),
            main: Vec::new(),
            other: Vec::new(),
            speakers: Vec::new(),
            names: HashMap::new(),
            styles: HashMap::new(),
            both: true,
            dialogue_sync: true,
            sounds: Sounds::Show,
            remove_sound: true,
            remove_music: false,
            remove_labels: false,
            new_speaker: false,
        }
    }
}

impl State {
    pub(super) fn transferring(&self) -> bool {
        self.tab == Tab::Transfer
    }
    fn add(&mut self, label: Option<String>, style: (Option<Color32>, Option<u8>)) -> usize {
        const COLORS: [Color32; 6] = [
            Color32::from_rgb(255, 215, 0),
            Color32::from_rgb(37, 235, 250),
            Color32::from_rgb(165, 255, 153),
            Color32::from_rgb(255, 160, 213),
            Color32::from_rgb(255, 183, 92),
            Color32::from_rgb(193, 176, 255),
        ];
        let id = self.speakers.len();
        let imported = style != (None, None);
        self.speakers.push(Speaker {
            name: label.unwrap_or_else(|| format!("Speaker {}", id + 1)),
            color: style.0.unwrap_or(if imported {
                Color32::WHITE
            } else {
                COLORS[id % COLORS.len()]
            }),
            position: style.1.unwrap_or(if imported {
                2
            } else {
                [1, 3, 2, 7, 9, 8][id % 6]
            }),
        });
        id
    }

    fn analyze(&mut self, cue: &Cue) -> Annotation {
        let d = detect::detect(&cue.text);
        let style = if cue.text.contains(r"{\") || cue.text.contains('<') {
            formatting::speaker_style(&cue.text)
        } else {
            (None, None)
        };
        let speaker = if d.kind != Kind::Dialogue {
            None
        } else if let Some(label) = d.speaker {
            let key = label.to_lowercase();
            let id = self.names.get(&key).copied().unwrap_or_else(|| {
                let id = self.add(Some(label), style);
                self.names.insert(key, id);
                id
            });
            Some(id)
        } else if style != (None, None) {
            Some(self.styles.get(&style).copied().unwrap_or_else(|| {
                let id = self.add(None, style);
                self.styles.insert(style, id);
                id
            }))
        } else {
            None
        };
        Annotation {
            embedded: false,
            detected: d.kind,
            correction: None,
            speaker,
            assignment: None,
        }
    }

    pub fn ensure_tracks(&mut self, main: &[Cue], other: &[Cue]) {
        if self.main.len() != main.len() {
            self.reset_main(main);
        }
        if self.other.len() != other.len() {
            self.set_other(other);
        }
    }
    pub fn set_other(&mut self, other: &[Cue]) {
        self.transfer.plan = None;
        self.other = other.iter().map(|cue| self.analyze(cue)).collect();
    }
    pub fn register_styles(&mut self) {
        for (id, s) in self.speakers.iter().enumerate() {
            self.styles.insert((Some(s.color), Some(s.position)), id);
        }
    }
    pub fn reset_main(&mut self, main: &[Cue]) {
        self.main = main.iter().map(|cue| self.analyze(cue)).collect();
    }
    pub fn swap(&mut self) {
        self.transfer.plan = None;
        std::mem::swap(&mut self.main, &mut self.other);
    }
    pub fn splice(
        &mut self,
        at: usize,
        removed: usize,
        cues: &[Cue],
        saved: Option<Vec<Annotation>>,
    ) -> Vec<Annotation> {
        self.transfer.plan = None;
        let fresh = saved.unwrap_or_else(|| {
            cues.iter()
                .enumerate()
                .map(|(i, c)| {
                    let mut a = self.analyze(c);
                    if removed == cues.len() || removed == 1 && cues.len() == 2 {
                        let old = self.main[at + i.min(removed - 1)];
                        a.embedded = old.embedded;
                        a.correction = old.correction;
                        a.assignment = old.assignment;
                    }
                    a
                })
                .collect()
        });
        self.main.splice(at..at + removed, fresh).collect()
    }
    pub fn retained(&mut self, indices: &[usize], rows: &[Cue]) -> Vec<Annotation> {
        indices
            .iter()
            .zip(rows)
            .map(|(&i, cue)| {
                let prior = self.main[i];
                let mut a = self.analyze(cue);
                a.embedded = prior.embedded;
                a.correction = prior.correction;
                a.assignment = prior.assignment.or(prior.speaker.map(Some));
                a
            })
            .collect()
    }
    fn track(&self, main: bool) -> &[Annotation] {
        if main {
            &self.main
        } else {
            &self.other
        }
    }
    fn entry_mut(&mut self, main: bool, i: usize) -> &mut Annotation {
        if main {
            &mut self.main[i]
        } else {
            &mut self.other[i]
        }
    }
}

impl Editor {
    pub(super) fn sdh_kind(&self, main: bool, index: usize) -> Option<Kind> {
        self.sdh
            .track(main)
            .get(index)
            .map(Annotation::kind)
            .filter(|k| *k != Kind::Dialogue)
    }
    pub(super) fn speaker_id(&self, main: bool, i: usize) -> Option<usize> {
        let a = self.sdh.track(main).get(i)?;
        if a.kind() != Kind::Dialogue {
            return None;
        }
        if let Some(id) = a.assignment {
            return id;
        }
        if self.session.dual_open && self.sdh.both {
            if let Some(b) = self
                .aligned_partner(main, i)
                .and_then(|j| self.sdh.track(!main).get(j))
                .filter(|b| b.kind() == Kind::Dialogue)
            {
                if let Some(id) = b.assignment {
                    return id;
                }
                // A reference can supply a style for an unlabelled editable cue.
                // For different localized names the editable speaker wins.
                if !main && b.speaker.is_some() {
                    return b.speaker;
                }
                return a.speaker.or(b.speaker);
            }
        }
        a.speaker
    }
    pub(super) fn sdh_marker(&self, main: bool, i: usize) -> Option<(Color32, String)> {
        if !self.sdh.open {
            return None;
        }
        if let Some(k) = self.sdh_kind(main, i) {
            return Some((
                Color32::from_rgb(135, 104, 235),
                if k == Kind::Music {
                    "Music"
                } else {
                    "Sound effect"
                }
                .to_owned(),
            ));
        }
        let speaker = self.sdh.speakers.get(self.speaker_id(main, i)?)?;
        Some((speaker.color, speaker.name.clone()))
    }
    fn uses_embedded(&self, main: bool, i: usize) -> bool {
        self.sdh.track(main).get(i).is_some_and(|a| a.embedded)
    }
    pub(super) fn caption<'a>(
        &self,
        main: bool,
        i: usize,
        text: &'a str,
    ) -> Option<formatting::Caption<'a>> {
        let mut line = formatting::Caption {
            text,
            color: None,
            position: None,
        };
        if self.sdh.open {
            if self.sdh_kind(main, i).is_some() {
                match self.sdh.sounds {
                    Sounds::Hide => return None,
                    Sounds::Dim => line.color = Some(Color32::from_gray(153)),
                    Sounds::Show => {}
                }
            } else if let Some(id) = self
                .speaker_id(main, i)
                .filter(|_| !self.uses_embedded(main, i))
            {
                let s = &self.sdh.speakers[id];
                line.color = Some(s.color);
                line.position = Some(s.position);
            }
        }
        Some(line)
    }
    fn review_speakers(&mut self) -> Result<(), String> {
        self.commit()?;
        let mut copy = self.cues.clone();
        let mut bytes = 0;
        for (i, c) in copy.iter_mut().enumerate() {
            if let Some(id) = self.speaker_id(true, i) {
                let s = &self.sdh.speakers[id];
                c.text = formatting::style_speaker(&c.text, s.color, s.position);
            }
            bytes += c.text.len();
            if c.text.len() > 65536 || bytes > 16 * 1024 * 1024 {
                return Err("Speaker formatting exceeds the subtitle size limit.".into());
            }
        }
        let mut proposal = Proposal::new(
            &self.cues,
            copy,
            "Speaker colours and positions · editable SRT only".into(),
        )?;
        proposal.speaker_styles = true;
        self.session.proposal = Some(proposal);
        Ok(())
    }
    fn review_sdh(&mut self) -> Result<(), String> {
        self.commit()?;
        let s = &self.sdh;
        let mut copy = Vec::new();
        let mut keep = Vec::new();
        for (i, (cue, a)) in self.cues.iter().zip(&s.main).enumerate() {
            let remove = match a.kind() {
                Kind::Sound => s.remove_sound,
                Kind::Music => s.remove_music,
                Kind::Dialogue => false,
            };
            let text = if remove {
                String::new()
            } else if a.correction.is_some() || a.kind() != Kind::Dialogue {
                cue.text.clone()
            } else {
                detect::clean(&cue.text, s.remove_sound, s.remove_music, s.remove_labels)
            };
            if text.trim().is_empty() {
                if super::links::lookup(&self.links, true, i).is_some() {
                    return Err(format!("Cue {} is manually matched. Unlink it or mark it as dialogue before removing it.",i+1));
                }
                continue;
            }
            copy.push(Cue { text, ..*cue });
            keep.push(i);
        }
        let mut proposal =
            Proposal::new(&self.cues, copy, "SDH cleanup · editable track only".into())?;
        // Review each original cue only once. Deleting a sound near the
        // beginning should not show the remainder as unrelated text edits.
        proposal.changed = (0..self.cues.len())
            .filter(|&i| {
                keep.binary_search(&i)
                    .map_or(true, |j| self.cues[i] != proposal.cues[j])
            })
            .collect();
        proposal.retained = Some(keep);
        self.session.proposal = Some(proposal);
        Ok(())
    }
}

pub(super) fn classify(text: &str) -> (u8, bool) {
    let d = detect::detect(text);
    (
        match d.kind {
            Kind::Dialogue => 0,
            Kind::Sound => 1,
            Kind::Music => 2,
        },
        d.speaker.is_some(),
    )
}
