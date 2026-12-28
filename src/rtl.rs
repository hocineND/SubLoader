//! Optional export-only protection for players that use a left-to-right paragraph for both lines.
use crate::subtitle_text::Cue;
use std::borrow::Cow;

fn needs_marks(line: &str) -> bool {
    if line.contains([
        '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{2066}', '\u{2067}',
    ]) {
        return false;
    }
    let trimmed = line.trim();
    let mut tag = false;
    let first = trimmed.chars().find(|&c| match c {
        '<' => {
            tag = true;
            false
        }
        '>' => {
            tag = false;
            false
        }
        _ => !tag && c.is_alphabetic(),
    });
    matches!(
        first,
        Some('\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
    ) && (trimmed.starts_with(|c: char| !c.is_alphabetic())
        || trimmed.ends_with(|c: char| !c.is_alphabetic()))
}
pub fn protect(cues: &[Cue], enabled: bool) -> Result<Cow<'_, [Cue]>, String> {
    let mut out = Cow::Borrowed(cues);
    if !enabled {
        return Ok(out);
    }
    let mut added = 0;
    for (i, c) in cues.iter().enumerate() {
        if !c.text.lines().any(needs_marks) {
            continue;
        }
        let mut text = String::new();
        for (j, line) in c.text.split('\n').enumerate() {
            if j > 0 {
                text.push('\n')
            }
            if needs_marks(line) {
                text.push('\u{200f}');
                text.push_str(line);
                text.push('\u{200f}');
                added += 6;
            } else {
                text.push_str(line)
            }
        }
        if text.len() > 65536 || added > 2 * 1024 * 1024 {
            return Err("Too many direction marks. Disable RTL punctuation protection and retry.".into());
        }
        out.to_mut()[i].text = text;
    }
    Ok(out)
}
#[test]
fn keep_latin_and_existing_marks_intact() {
    let cues = [Cue {
        start_ms: 0,
        end_ms: 900,
        text: "Hallo!\nصباح الخير!\nHello يا صديقي!".into(),
    }];
    let result = protect(&cues, true).unwrap();
    assert_eq!(
        result[0].text,
        "Hallo!\n\u{200f}صباح الخير!\u{200f}\nHello يا صديقي!"
    );
    assert_eq!(protect(&result, true).unwrap(), result);
    assert_eq!(protect(&cues, false).unwrap().as_ref(), &cues);
}
