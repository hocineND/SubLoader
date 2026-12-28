//! Shared, lossless subtitle decoding. Unicode first, conservative legacy
//! inference second. Never replace invalid bytes or rewrite the source.
use encoding_rs::{
    BIG5, EUC_KR, GB18030, ISO_8859_2, SHIFT_JIS, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252,
    WINDOWS_1253, WINDOWS_1254, WINDOWS_1255, WINDOWS_1256, WINDOWS_1257, WINDOWS_1258,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Encoding {
    #[default]
    Auto,
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Windows1256,
    Windows1250,
    Iso88592,
    Windows1251,
    Windows1253,
    Windows1254,
    Windows1255,
    Windows1257,
    Windows1258,
    ShiftJis,
    Gb18030,
    Big5,
    EucKr,
}
impl Encoding {
    pub(crate) const ALL: [Self; 18] = [
        Self::Auto,
        Self::Utf8,
        Self::Utf16Le,
        Self::Utf16Be,
        Self::Windows1252,
        Self::Windows1256,
        Self::Windows1250,
        Self::Iso88592,
        Self::Windows1251,
        Self::Windows1253,
        Self::Windows1254,
        Self::Windows1255,
        Self::Windows1257,
        Self::Windows1258,
        Self::ShiftJis,
        Self::Gb18030,
        Self::Big5,
        Self::EucKr,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252 (Western Europe)",
            Self::Windows1256 => "Windows-1256 (Arabic)",
            Self::Windows1250 => "Windows-1250 (Central Europe)",
            Self::Iso88592 => "ISO-8859-2 (Central Europe)",
            Self::Windows1251 => "Windows-1251 (Cyrillic)",
            Self::Windows1253 => "Windows-1253 (Greek)",
            Self::Windows1254 => "Windows-1254 (Turkish)",
            Self::Windows1255 => "Windows-1255 (Hebrew)",
            Self::Windows1257 => "Windows-1257 (Baltic)",
            Self::Windows1258 => "Windows-1258 (Vietnamese)",
            Self::ShiftJis => "Shift_JIS (Japanese)",
            Self::Gb18030 => "GB18030 (Chinese)",
            Self::Big5 => "Big5 (Traditional Chinese)",
            Self::EucKr => "EUC-KR (Korean)",
        }
    }
    fn codec(self) -> Option<&'static encoding_rs::Encoding> {
        Some(match self {
            Self::Windows1252 => WINDOWS_1252,
            Self::Windows1256 => WINDOWS_1256,
            Self::Windows1250 => WINDOWS_1250,
            Self::Iso88592 => ISO_8859_2,
            Self::Windows1251 => WINDOWS_1251,
            Self::Windows1253 => WINDOWS_1253,
            Self::Windows1254 => WINDOWS_1254,
            Self::Windows1255 => WINDOWS_1255,
            Self::Windows1257 => WINDOWS_1257,
            Self::Windows1258 => WINDOWS_1258,
            Self::ShiftJis => SHIFT_JIS,
            Self::Gb18030 => GB18030,
            Self::Big5 => BIG5,
            Self::EucKr => EUC_KR,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Method {
    UnicodeBom,
    Utf8Valid,
    Utf16Pattern,
    LegacyLikely,
    LegacyCompatible,
    Manual,
}
impl Method {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::UnicodeBom => "Unicode byte-order mark",
            Self::Utf8Valid => "Valid UTF-8 bytes",
            Self::Utf16Pattern => "UTF-16 byte pattern",
            Self::LegacyLikely => "Estimated from text and language",
            Self::LegacyCompatible => "Compatible legacy code page (same decoded text)",
            Self::Manual => "Manually selected",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Detected {
    pub encoding: Encoding,
    pub method: Method,
}

fn bom(bytes: &[u8]) -> Result<Option<(Encoding, usize)>, String> {
    if bytes.starts_with(&[0xFF, 0xFE, 0, 0]) || bytes.starts_with(&[0, 0, 0xFE, 0xFF]) {
        return Err("UTF-32 is not supported.".into());
    }
    Ok(if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        Some((Encoding::Utf8, 3))
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        Some((Encoding::Utf16Le, 2))
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some((Encoding::Utf16Be, 2))
    } else {
        None
    })
}
fn valid_text(text: &str) -> bool {
    !text
        .chars()
        .any(|c| (c.is_control() && !matches!(c, '\t' | '\r' | '\n')))
}
fn explicit(raw: &[u8], encoding: Encoding) -> Result<String, String> {
    let text = match encoding {
        Encoding::Utf8 => std::str::from_utf8(raw)
            .map_err(|_| "Invalid UTF-8 sequence.")?
            .to_owned(),
        Encoding::Utf16Le | Encoding::Utf16Be => {
            if raw.len() % 2 != 0 {
                return Err("Incomplete UTF-16 code unit.".into());
            }
            let units = raw
                .chunks_exact(2)
                .map(|p| {
                    if encoding == Encoding::Utf16Le {
                        u16::from_le_bytes([p[0], p[1]])
                    } else {
                        u16::from_be_bytes([p[0], p[1]])
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&units).map_err(|_| "Invalid UTF-16 sequence.")?
        }
        e => e
            .codec()
            .ok_or("Select a subtitle encoding.")?
            .decode_without_bom_handling_and_without_replacement(raw)
            .ok_or("Invalid legacy byte sequence.")?
            .into_owned(),
    };
    if !valid_text(&text) {
        return Err(
            "Unexpected control characters. Check the encoding or choose a text subtitle.".into(),
        );
    }
    Ok(text)
}
fn utf16_pattern(bytes: &[u8]) -> Option<Encoding> {
    if bytes.len() < 4 || bytes.len() % 2 != 0 {
        return None;
    }
    let sample = bytes.chunks_exact(2).take(65536);
    let mut count = 0;
    let mut even = 0;
    let mut odd = 0;
    for pair in sample {
        count += 1;
        even += usize::from(pair[0] == 0);
        odd += usize::from(pair[1] == 0);
    }
    // Text subtitle timestamps contain ASCII, even when the dialogue doesn't.
    if odd * 5 >= count && odd >= even * 5 + 2 {
        Some(Encoding::Utf16Le)
    } else if even * 5 >= count && even >= odd * 5 + 2 {
        Some(Encoding::Utf16Be)
    } else {
        None
    }
}
fn script(c: char) -> u8 {
    match c {
        '\u{0600}'..='\u{06ff}' | '\u{0750}'..='\u{077f}' | '\u{08a0}'..='\u{08ff}' => 1,
        '\u{0400}'..='\u{052f}' => 2,
        '\u{0370}'..='\u{03ff}' => 3,
        '\u{0590}'..='\u{05ff}' => 4,
        _ if c.is_alphabetic() && c as u32 <= 0x024f => 0,
        _ => 5,
    }
}
/// Complete non-Latin words distinguish Arabic from accents inside a Latin
/// word. A filename/language prior is never a reason to reinterpret valid UTF-8.
fn legacy_score(text: &str, e: Encoding, hint: Option<&str>) -> (i32, bool) {
    let s = text.chars().take(100_000).collect::<String>();
    let mut latin = 0;
    let mut native = 0;
    let mut mixed = 0;
    let mut polish = 0;
    let mut western = 0;
    let mut uncommon = 0;
    let wanted = match e {
        Encoding::Windows1256 => 1,
        Encoding::Windows1251 => 2,
        Encoding::Windows1253 => 3,
        Encoding::Windows1255 => 4,
        _ => 0,
    };
    for word in s.split(|c: char| !c.is_alphabetic()) {
        if word.is_empty() {
            continue;
        }
        let mut counts = [0usize; 6];
        for c in word.chars() {
            counts[script(c) as usize] += 1;
        }
        if counts[0] > 0 && counts[1..].iter().sum::<usize>() > 0 {
            mixed += 1;
        }
        if counts[0] >= 2 && counts[0] == counts.iter().sum::<usize>() {
            latin += 1;
        }
        if wanted != 0 && counts[wanted] >= 2 && counts[wanted] == counts.iter().sum::<usize>() {
            native += counts[wanted].min(12) as i32;
        }
    }
    for c in s.chars().filter(|c| !c.is_ascii() && c.is_alphabetic()) {
        if "ąćęłńśźżĄĆĘŁŃŚŹŻ".contains(c) {
            polish += 1;
        } else if "äöüßÄÖÜéèêëàâáãçÇñÑíìîïóòôõúùûýÿÉÈÊËÀÂÁÃÍÌÎÏÓÒÔÕÚÙÛøØæÆœŒ".contains(c)
        {
            western += 1;
        } else if script(c) == 0 {
            uncommon += 1;
        }
    }
    let known_polish = hint == Some("PL");
    let known_western = matches!(hint, Some("DE" | "EN" | "FR" | "ES" | "IT" | "PT"));
    if wanted != 0 {
        // Require a real word rather than a single accented byte. Cross-script
        // words are strong evidence against a mistaken code page.
        let prior = if wanted == 1 && hint == Some("AR") {
            8
        } else {
            0
        };
        return (
            native * 7 + prior - mixed * 9,
            native >= 2 && (native >= 4 || prior > 0) && native >= mixed * 2,
        );
    }
    let bonus = match e {
        Encoding::Windows1252 => {
            if known_western {
                8
            } else {
                3
            }
        }
        Encoding::Windows1250 | Encoding::Iso88592 => {
            if known_polish {
                10
            } else {
                0
            }
        }
        _ => 0,
    };
    let p = if known_polish {
        polish * 7
    } else if polish >= 2 {
        polish * 3
    } else {
        -polish * 2
    };
    let western = if known_polish { western } else { western * 2 };
    let score = latin.min(100) + bonus + p + western - uncommon * 4 - mixed * 9;
    (score, latin > 0 || polish > 0)
}
fn legacy(raw: &[u8], language: Option<&str>) -> Result<(String, Detected), String> {
    let hint = language.and_then(crate::language::code);
    let mut candidates: Vec<(i32, Encoding, String)> = Vec::new();
    for e in [
        Encoding::Windows1252,
        Encoding::Windows1250,
        Encoding::Iso88592,
        Encoding::Windows1256,
        Encoding::Windows1251,
        Encoding::Windows1253,
        Encoding::Windows1255,
    ] {
        if let Ok(text) = explicit(raw, e) {
            let (score, plausible) = legacy_score(&text, e, hint);
            if plausible {
                candidates.push((score, e, text));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let Some((score, encoding, text)) = candidates.first() else {
        return Err(
            "Could not detect a text encoding. Choose the original encoding manually.".into(),
        );
    };
    let equivalent = candidates.iter().skip(1).any(|c| c.2 == *text);
    if candidates
        .iter()
        .skip(1)
        .any(|c| c.2 != *text && score - c.0 < 4)
    {
        return Err("Ambiguous legacy encoding. Choose the original encoding manually and check the preview.".into());
    }
    Ok((
        text.clone(),
        Detected {
            encoding: *encoding,
            method: if equivalent {
                Method::LegacyCompatible
            } else {
                Method::LegacyLikely
            },
        },
    ))
}
pub(crate) fn detect(
    bytes: &[u8],
    mode: Encoding,
    language: Option<&str>,
) -> Result<(String, Detected), String> {
    if let Some((kind, n)) = bom(bytes)? {
        if mode != Encoding::Auto && mode != kind {
            return Err("Selected encoding conflicts with the file's Unicode BOM.".into());
        }
        return Ok((
            explicit(&bytes[n..], kind)?,
            Detected {
                encoding: kind,
                method: if mode == Encoding::Auto {
                    Method::UnicodeBom
                } else {
                    Method::Manual
                },
            },
        ));
    }
    if mode != Encoding::Auto {
        return Ok((
            explicit(bytes, mode)?,
            Detected {
                encoding: mode,
                method: Method::Manual,
            },
        ));
    }
    if bytes.contains(&0) {
        if let Some(kind) = utf16_pattern(bytes) {
            return Ok((
                explicit(bytes, kind)?,
                Detected {
                    encoding: kind,
                    method: Method::Utf16Pattern,
                },
            ));
        }
        return Err(
            "Unexpected NUL bytes. Choose UTF-16 manually if this is a text subtitle.".into(),
        );
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        if !valid_text(text) {
            return Err("Unexpected control characters. Choose a text subtitle.".into());
        }
        return Ok((
            text.into(),
            Detected {
                encoding: Encoding::Utf8,
                method: Method::Utf8Valid,
            },
        ));
    }
    legacy(bytes, language)
}
#[cfg(test)]
fn decode(bytes: &[u8], mode: Encoding) -> Result<(String, Encoding), String> {
    detect(bytes, mode, None).map(|(text, info)| (text, info.encoding))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_boms_and_bomless() {
        assert_eq!(
            decode(&[0xef, 0xbb, 0xbf, b'A'], Encoding::Auto).unwrap(),
            ("A".into(), Encoding::Utf8)
        );
        assert_eq!(
            decode(&[0xff, 0xfe, 0x41, 0], Encoding::Auto).unwrap(),
            ("A".into(), Encoding::Utf16Le)
        );
        assert_eq!(
            decode(&[0xfe, 0xff, 0, 0x41], Encoding::Auto).unwrap(),
            ("A".into(), Encoding::Utf16Be)
        );
        for mode in [Encoding::Utf16Le, Encoding::Utf16Be] {
            let text = "1\n00:00:01,000 --> 00:00:02,000\nGuten Morgen!\n";
            let bytes = text
                .encode_utf16()
                .flat_map(|u| {
                    if mode == Encoding::Utf16Le {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(
                detect(&bytes, Encoding::Auto, None).unwrap(),
                (
                    text.into(),
                    Detected {
                        encoding: mode,
                        method: Method::Utf16Pattern
                    }
                )
            );
        }
    }
    #[test]
    fn western_arabic_polish() {
        assert_eq!(
            decode(b"Gr\xfc\xdfe", Encoding::Windows1252).unwrap().0,
            "Grüße"
        );
        assert_eq!(
            decode(&[0xe3, 0xd1, 0xcd, 0xc8, 0xc7], Encoding::Windows1256)
                .unwrap()
                .0,
            "مرحبا"
        );
        assert_eq!(
            decode(&[0xa3, 0xf3, 0x64, 0x9f], Encoding::Windows1250)
                .unwrap()
                .0,
            "Łódź"
        );
        for (text, codec, lang, expected) in [
            (
                "Guten Morgen. Grüße und schöne Träume.",
                WINDOWS_1252,
                "DE",
                Encoding::Windows1252,
            ),
            (
                "مرحبا كيف حالك اليوم",
                WINDOWS_1256,
                "AR",
                Encoding::Windows1256,
            ),
            (
                "Łódź, żółć, zażółć gęślą jaźń.",
                WINDOWS_1250,
                "PL",
                Encoding::Windows1250,
            ),
        ] {
            let (encoded, _, errors) = codec.encode(text);
            assert!(!errors);
            let (out, info) = detect(&encoded, Encoding::Auto, Some(lang)).unwrap();
            assert_eq!(out, text);
            assert_eq!(info.encoding, expected);
        }
    }
    #[test]
    fn invalid_and_conflicts() {
        assert!(decode(&[0xff], Encoding::Auto).is_err());
        assert!(decode(&[0xff, 0xfe, 0], Encoding::Auto).is_err());
        assert!(decode(&[0xff, 0xfe, 0x41, 0], Encoding::Windows1252).is_err());
        assert!(decode(&[0x41, 0], Encoding::Auto).is_err());
        assert!(decode(&[0, 0, 0, 0, 0], Encoding::Auto).is_err());
    }
    #[test]
    fn user_fixture_if_supplied() {
        let Some(p) = std::env::var_os("SUBLOADER_ENCODING_TEST_FILE") else {
            return;
        };
        let bytes = std::fs::read(p).unwrap();
        let (text, info) = detect(&bytes, Encoding::Auto, Some("DE")).unwrap();
        assert_eq!(info.encoding, Encoding::Windows1252);
        assert!(crate::subtitle_text::parse_srt(&text).unwrap().len() > 500);
        assert_eq!(text.chars().filter(|c| *c == '\u{fffd}').count(), 0);
    }
}
