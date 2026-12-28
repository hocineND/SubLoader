//! Editor-only ASS/SSA style recovery after subtitle_formats::parse. Source
//! events supply formatting only. All displayed dialogue and times come from
//! the validated cues, even if a style definition is malformed.
use crate::subtitle_text::Cue;
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Clone, Copy, Default)]
struct Style {
    italic: bool,
    rgb: Option<u32>,
    align: Option<u8>,
}
type Styles = HashMap<String, Style>;

// ASS stores [alpha]BlueGreenRed. SSA often uses signed decimal values.
fn color(raw: &str) -> Option<u32> {
    let v = raw.trim();
    let bgr = if let Some(hex) = v.strip_prefix("&H").or_else(|| v.strip_prefix("&h")) {
        let hex = hex.trim_end_matches('&');
        if hex.len() > 8 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok()?
    } else {
        let n = v.parse::<i64>().ok()?;
        if !(i32::MIN as i64..=u32::MAX as i64).contains(&n) {
            return None;
        }
        n as u32
    };
    Some(bgr.swap_bytes() >> 8)
}

fn alignment(raw: &str, legacy: bool) -> Option<u8> {
    let n = raw.trim().parse::<u8>().ok()?;
    if !legacy {
        return (1..=9).contains(&n).then_some(n);
    }
    match n {
        1..=3 => Some(n),
        5..=7 => Some(n + 2),
        9..=11 => Some(n - 5),
        _ => None,
    }
}

fn field<'a>(columns: &[&str], values: &[&'a str], name: &str) -> Option<&'a str> {
    let index = columns
        .iter()
        .position(|key| key.eq_ignore_ascii_case(name))?;
    values.get(index).map(|v| v.trim())
}

fn key(name: &str) -> String {
    name.trim().trim_start_matches('*').to_lowercase()
}

fn styles(input: &str) -> Styles {
    let mut result = Styles::new();
    let mut version = None;
    let mut columns = Vec::new();
    for line in input.lines().map(str::trim) {
        if line.starts_with('[') {
            version = if line.eq_ignore_ascii_case("[V4+ Styles]") {
                Some(false)
            } else if line.eq_ignore_ascii_case("[V4 Styles]") {
                Some(true)
            } else {
                None
            };
            columns.clear();
            continue;
        }
        let Some(legacy) = version else { continue };
        let Some((kind, value)) = line.split_once(':') else {
            continue;
        };
        if kind.trim().eq_ignore_ascii_case("Format") {
            columns = value.split(',').map(str::trim).take(65).collect();
        } else if kind.trim().eq_ignore_ascii_case("Style") && columns.len() <= 64 {
            let row: Vec<_> = value.split(',').take(65).collect();
            // The common v4/v4+ layouts can omit Format entirely.
            let (name, primary, position) = if columns.is_empty() {
                if row.len() != if legacy { 18 } else { 23 } {
                    continue;
                }
                (
                    row[0],
                    Some(row[3]),
                    Some(row[if legacy { 12 } else { 18 }]),
                )
            } else {
                if row.len() != columns.len() {
                    continue;
                }
                let Some(name) = field(&columns, &row, "Name") else {
                    continue;
                };
                let primary = field(&columns, &row, "PrimaryColour")
                    .or_else(|| field(&columns, &row, "PrimaryColor"));
                (name, primary, field(&columns, &row, "Alignment"))
            };
            let name = key(name);
            if name.is_empty() {
                continue;
            }
            let mut style = Style {
                italic: (if columns.is_empty() {
                    row.get(8).copied()
                } else {
                    field(&columns, &row, "Italic")
                })
                .is_some_and(|x| matches!(x.trim(), "1" | "-1")),
                rgb: primary.and_then(color),
                align: position.and_then(|v| alignment(v, legacy)),
            };
            if name == "default" {
                // A plain white, bottom-centre default carries no speaker identity.
                if style.rgb == Some(0xffffff) {
                    style.rgb = None;
                }
                if style.rgb.is_none() && style.align == Some(2) {
                    style.align = None;
                }
            }
            result.insert(name, style);
        }
    }
    result
}

// Skip transform arguments as a unit. A color inside \t(...) is animated,
// so treating it as the primary color for the entire cue would be misleading.
fn overrides(block: &str, base: Style, styles: &Styles, active: &mut Style) {
    let mut depth = 0usize;
    for tag in block.split('\\') {
        if depth == 0 {
            let tag = tag.trim();
            if matches!(tag, "i1" | "i0" | "i") {
                active.italic = if tag == "i" { base.italic } else { tag == "i1" };
            } else if let Some(raw) = tag.strip_prefix("an") {
                if let Some(n) = alignment(raw, false) {
                    active.align = Some(n);
                }
            } else if let Some(raw) = tag.strip_prefix('a') {
                if let Some(n) = alignment(raw, true) {
                    active.align = Some(n);
                }
            } else if let Some(raw) = tag.strip_prefix("1c").or_else(|| tag.strip_prefix('c')) {
                if raw.is_empty() {
                    active.rgb = base.rgb;
                } else if let Some(rgb) = color(raw) {
                    active.rgb = Some(rgb);
                }
            } else if let Some(name) = tag.strip_prefix('r') {
                let reset = styles.get(&key(name)).copied().unwrap_or(base);
                active.rgb = reset.rgb;
                active.italic = reset.italic;
            }
        }
        for b in tag.bytes() {
            if b == b'(' {
                depth += 1;
            }
            if b == b')' {
                depth = depth.saturating_sub(1);
            }
        }
    }
}

fn styled(raw: &str, plain: &str, base: Style, styles: &Styles) -> Option<String> {
    let mut state = base;
    let mut shown = None;
    let mut remaining = plain;
    let mut output = String::new();
    let mut source = raw;
    loop {
        let (part, over) = source
            .split_once("{\\")
            .map_or((source, None), |(head, rest)| (head, Some(rest)));
        if !part.is_empty() {
            // Require exact correspondence with the validated text. Fall
            // back to the untouched cue for escapes split across overrides.
            let decoded = part
                .replace("\\N", "\n")
                .replace("\\n", "\n")
                .replace("\\h", "\u{a0}");
            let (chunk, tail) = remaining.split_at_checked(decoded.len())?;
            if chunk != decoded {
                return None;
            }
            remaining = tail;
            if state.rgb != shown {
                if shown.is_some() {
                    output.push_str("</font>");
                }
                if let Some(rgb) = state.rgb {
                    write!(&mut output, r##"<font color="#{rgb:06X}">"##).ok()?;
                }
                shown = state.rgb;
            }
            if state.italic {
                output.push_str("<i>");
            }
            output.push_str(chunk);
            if state.italic {
                output.push_str("</i>");
            }
            if output.len() > 64 * 1024 {
                return None;
            }
        }
        let Some(over) = over else {
            break;
        };
        let (block, tail) = over.split_once('}')?;
        overrides(block, base, styles, &mut state);
        source = tail;
    }
    if !remaining.is_empty() {
        return None;
    }
    if shown.is_some() {
        output.push_str("</font>");
    }
    if let Some(n) = state.align {
        output.insert_str(0, &format!(r"{{\an{n}}}"));
    }
    (output.len() <= 64 * 1024 && output != plain).then_some(output)
}

pub(super) fn enrich(input: &str, cues: &mut [Cue]) {
    let normalized = input
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let styles = styles(&normalized);
    let mut events = false;
    let mut columns = Vec::new();
    let mut cues = cues.iter_mut();
    for line in normalized.lines().map(str::trim_start) {
        if line.starts_with('[') {
            events = line.trim_end().eq_ignore_ascii_case("[Events]");
            columns.clear();
            continue;
        }
        if !events {
            continue;
        }
        let Some((kind, value)) = line.split_once(':') else {
            continue;
        };
        if kind.trim().eq_ignore_ascii_case("Format") {
            columns = value.split(',').map(str::trim).take(65).collect();
        } else if kind.trim().eq_ignore_ascii_case("Dialogue") {
            let Some(cue) = cues.next() else { return };
            let row: Vec<_> = value.trim_start().splitn(columns.len(), ',').collect();
            let Some(&raw) = row.last() else { continue };
            let name = field(&columns, &row, "Style").map(key).unwrap_or_default();
            let base = styles
                .get(&name)
                .or_else(|| styles.get("default"))
                .copied()
                .unwrap_or_default();
            if !base.italic && base.align.is_none() && base.rgb.is_none() && !raw.contains("{\\") {
                continue;
            }
            if let Some(text) = styled(raw, &cue.text, base, &styles) {
                // Styled exports can explicitly repeat the ordinary Default
                // color and bottom-center slot. That combination is neutral.
                if name == "default"
                    && text
                        .strip_prefix(r"{\an2}")
                        .unwrap_or(&text)
                        .strip_prefix(r##"<font color="#FFFFFF">"##)
                        .and_then(|s| s.strip_suffix("</font>"))
                        == Some(cue.text.as_str())
                {
                    continue;
                }
                cue.text = text;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        subtitle_encoding::Encoding,
        subtitle_formats::{parse, Format},
    };

    fn load(input: &str, format: Format) -> Vec<Cue> {
        let mut cues = parse(input, format).unwrap();
        enrich(input, &mut cues);
        cues
    }

    #[test]
    fn italic_overrides_survive_editor_import() {
        let input = r"[Events]
Format: Start, End, Text
Dialogue: 0:00:00.00,0:00:01.00,{\i1}One{\i0} two";
        assert_eq!(load(input, Format::Ass)[0].text, "<i>One</i> two");
    }

    #[test]
    fn editor_recovers_named_styles_without_changing_plain_conversion() {
        let input = "\u{feff}[V4+ Styles]\r\nFormat: Alignment, Name, PrimaryColour\r\n\
            Style: 7,Reporter,&H00432101\r\nStyle: 2,Default,&H00FFFFFF\r\n\
            [Events]\r\nFormat: End, Style, Start, Text\r\n\
            Comment: ignored\r\nDialogue: 0:00:02.30,Reporter,0:00:00.01,Guten, Morgen!\\Nصباح الخير\r\n\
            Dialogue: 0:00:04.00,Default,0:00:02.50,Ordinary line\r\n";
        let plain = parse(input, Format::Ass).unwrap();
        let path = std::env::temp_dir().join(format!(
            "subloader-speaker-styles-{}.ass",
            std::process::id()
        ));
        std::fs::write(&path, input).unwrap();
        let result = super::super::read_track(&path, Encoding::Auto);
        let _ = std::fs::remove_file(&path);
        let rows = result.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(plain[0].text, "Guten, Morgen!\nصباح الخير");
        assert_eq!(
            rows[0].text,
            "{\\an7}<font color=\"#012143\">Guten, Morgen!\nصباح الخير</font>"
        );
        assert_eq!((rows[0].start_ms, rows[0].end_ms), (10, 2300));
        assert_eq!(rows[1].text, "Ordinary line");
    }

    #[test]
    fn styled_default_white_does_not_create_a_speaker() {
        let input = r"[V4+ Styles]
Format: Name, PrimaryColour, Alignment
Style: Default,&H00FFFFFF,2
[Events]
Format: Style, Start, End, Text
Dialogue: Default,0:00:00.00,0:00:01.00,{\an2}{\1c&HFFFFFF&}Ordinary dialogue
Dialogue: Default,0:00:01.00,0:00:02.00,{\an7}{\1c&HFFFFFF&}A speaker
Dialogue: Default,0:00:02.00,0:00:03.00,{\an2}{\1c&H00D7FF&}Hallo!\N{\1c&H00D7FF&}مرحبا";
        let rows = load(input, Format::Ass);
        assert_eq!(rows[0].text, "Ordinary dialogue");
        assert_eq!(
            rows[1].text,
            r##"{\an7}<font color="#FFFFFF">A speaker</font>"##
        );
        assert_eq!(
            rows[2].text,
            "{\\an2}<font color=\"#FFD700\">Hallo!\nمرحبا</font>"
        );
    }

    #[test]
    fn legacy_style_uses_ssa_alignment_and_decimal_bgr() {
        let input="[V4 Styles]\nFormat: Name, PrimaryColor, Alignment\nStyle: Narrator,255,6\n\
            [Events]\nFormat: Style,Start,End,Text\nDialogue: Narrator,0:00:00.00,0:00:01.00,Hello\n";
        let rows = load(input, Format::Ssa);
        assert_eq!(
            rows[0].text,
            r##"{\an8}<font color="#FF0000">Hello</font>"##
        );
        assert_eq!(color("-16776961"), Some(0xff0000));
        assert_eq!(alignment("10", false), None);
        assert_eq!(alignment("11", false), None);
        assert_eq!(alignment("8", true), None);
        for (old, new) in [
            (1, 1),
            (2, 2),
            (3, 3),
            (5, 7),
            (6, 8),
            (7, 9),
            (9, 4),
            (10, 5),
            (11, 6),
        ] {
            assert_eq!(alignment(&old.to_string(), true), Some(new));
        }
    }

    #[test]
    fn static_overrides_take_priority_over_styles_and_keep_commas() {
        let input = r"[V4+ Styles]
Format: Name, PrimaryColour, Alignment
Style: Speaker,&H00FF0000,1
[Events]
Format: Style, Start, End, Text
Dialogue: Speaker,0:00:00.00,0:00:01.00,{\an9\c&HFFFF00&\b1}Hi, there!
Dialogue: Speaker,0:00:00.00,0:00:01.00,{\a10\1c&H0000FF&}A{\r}B
Dialogue: Speaker,0:00:00.00,0:00:01.00,{\t(0,200,\c&H00FFFF&)}Stay blue";
        let rows = load(input, Format::Ass);
        assert_eq!(
            rows[0].text,
            r##"{\an9}<font color="#00FFFF">Hi, there!</font>"##
        );
        assert_eq!(
            rows[1].text,
            r##"{\an5}<font color="#FF0000">A</font><font color="#0000FF">B</font>"##
        );
        assert_eq!(
            rows[2].text,
            r##"{\an1}<font color="#0000FF">Stay blue</font>"##
        );
    }

    #[test]
    fn every_ass_position_survives_without_styles() {
        for n in 1..=9 {
            let input=format!("[Events]\nFormat: Start, End, Text\nDialogue: 0:00:00.00,0:00:01.00,{{\\an{n}}}Test");
            assert_eq!(
                load(&input, Format::Ass)[0].text,
                format!("{{\\an{n}}}Test")
            );
        }
    }

    #[test]
    fn malformed_styles_cannot_inject_or_change_text() {
        let input = r"[V4+ Styles]
Format: Name, PrimaryColour, Alignment
Style: Broken,&Hzzzz,25
[Events]
Format: Style, Start, End, Text
Dialogue: Broken,0:00:00.00,0:00:01.00,{\an99\1c&HGG&}Text\hhere";
        assert_eq!(load(input, Format::Ass)[0].text, "Text\u{a0}here");
        assert!(styled(
            "{\\c&HAA&}Forged",
            "Original",
            Style::default(),
            &Styles::new()
        )
        .is_none());
        let oversized = "a".repeat(65535);
        assert!(styled(
            &oversized,
            &oversized,
            Style {
                align: Some(8),
                italic: false,
                rgb: None
            },
            &Styles::new()
        )
        .is_none());
    }

    #[test]
    fn drawing_overrides_are_rejected_before_editor_enrichment() {
        let path = std::env::temp_dir().join(format!(
            "subloader-speaker-drawings-{}.ssa",
            std::process::id()
        ));
        std::fs::write(
            &path,
            "[Events]\nFormat: Start,End,Text\nDialogue: 0:00:00.00,0:00:01.00,{\\an7\\p1}m 1 4",
        )
        .unwrap();
        let result = super::super::read_track(&path, Encoding::Auto);
        let _ = std::fs::remove_file(&path);
        assert!(result.err().is_some_and(|s| s.contains("drawing")));
    }
}
