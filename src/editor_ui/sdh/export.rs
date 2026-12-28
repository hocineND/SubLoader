//! Compose one ASS event per occupied position and time interval. Both languages
//! share one block so the player cannot reorder them to resolve a collision.
use super::{formatting, Cue, Editor};
use crate::subtitle_formats::{ass_stamp, ASS_HEADER};
use eframe::egui::Color32;
use std::fmt::Write;

// libass can use the first (Latin) line's base direction for the entire
// event. Surround standalone RTL lines with direction marks so that neutral
// final punctuation, such as an exclamation point, stays on the left.
fn bidi_lines(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            if line
                .replace(r"{\i1}", "")
                .replace(r"{\u1}", "")
                .replace(r"{\b1}", "")
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(|c| crate::subtitle_display::needs_rtl(c.encode_utf8(&mut [0; 4])))
                && !line.starts_with(['\u{200f}', '\u{202b}', '\u{2067}'])
            {
                format!("\u{200f}{line}\u{200f}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl Editor {
    pub(in crate::editor_ui) fn styled_ass(&self, dual: bool) -> Result<String, String> {
        let mut lanes: [[Vec<Cue>; 2]; 9] = std::array::from_fn(|_| Default::default());
        let mut bytes = 0;
        for main in [true, false] {
            if !main && !dual {
                break;
            }
            let track = if main {
                &self.cues
            } else {
                &self
                    .reference
                    .as_ref()
                    .ok_or("Choose a reference first.")?
                    .1
            };
            for (i, cue) in track.iter().enumerate() {
                let (color, position) = if let Some(id) = self
                    .speaker_id(main, i)
                    .filter(|_| !self.uses_embedded(main, i))
                {
                    let s = &self.sdh.speakers[id];
                    (s.color, s.position)
                } else {
                    let (ink, pos) = formatting::speaker_style(&cue.text);
                    (ink.unwrap_or(Color32::WHITE), pos.unwrap_or(2))
                };
                let text = formatting::plain(&cue.text);
                if text.contains(['{', '}', '\r', '\0'])
                    || text.contains("\\N")
                    || text.contains("\\n")
                    || text.contains("\\h")
                    || text.trim().is_empty()
                {
                    return Err(format!(
                        "Check cue {} for empty text, braces or literal ASS control sequences.",
                        i + 1
                    ));
                }
                let text = format!(
                    r"{{\1c&H{:02X}{:02X}{:02X}&}}{}",
                    color.b(),
                    color.g(),
                    color.r(),
                    bidi_lines(&formatting::ass_lines(&cue.text))
                );
                bytes += text.len();
                if text.len() > 65536 || bytes > 32 * 1024 * 1024 {
                    return Err("Styled subtitles exceed the size limit.".into());
                }
                // Quantize before computing active intervals. Adjacent events
                // always share a boundary even with sub-centisecond cues.
                let start_ms = cue.start_ms / 10 * 10;
                let end_ms = (cue.end_ms.div_ceil(10) * 10).max(start_ms + 10);
                lanes[position as usize - 1][usize::from(!main)].push(Cue {
                    start_ms,
                    end_ms,
                    text,
                });
            }
        }
        let mut events = Vec::new();
        let mut budget = 0;
        for (i, [a, b]) in lanes.iter().enumerate() {
            if a.is_empty() && b.is_empty() {
                continue;
            }
            for cue in crate::subtitle_ops::merge_tracks(a, b)?.cues {
                budget += cue.text.len() + 100;
                if events.len() >= 50_000 || budget > 40 * 1024 * 1024 {
                    return Err("Too many styled subtitle events.".into());
                }
                events.push((cue, i + 1));
            }
        }
        events.sort_by_key(|(c, _)| c.start_ms);
        let mut out = ASS_HEADER.to_string();
        for (c, pos) in events {
            writeln!(
                out,
                "Dialogue: 0,{},{},Default,,0,0,0,,{{\\an{pos}}}{}",
                ass_stamp(c.start_ms),
                ass_stamp(c.end_ms),
                c.text.replace('\n', "\\N")
            )
            .unwrap();
        }
        Ok(out)
    }
}
