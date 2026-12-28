//! ISO 639-1 identifiers used by the subtitle providers, in search preference order.
use std::path::Path;

pub(crate) const SUPPORTED: [(&str, &str); 8] = [
    ("DE", "German"),
    ("EN", "English"),
    ("AR", "Arabic"),
    ("FR", "French"),
    ("ES", "Spanish"),
    ("IT", "Italian"),
    ("PT", "Portuguese"),
    ("PL", "Polish"),
];

// Accept known aliases in release metadata. Never shorten arbitrary tags to two letters.
pub(crate) fn code(value: &str) -> Option<&'static str> {
    let value = value.trim();
    if let Some((code, _)) = SUPPORTED
        .iter()
        .find(|(code, name)| code.eq_ignore_ascii_case(value) || name.eq_ignore_ascii_case(value))
    {
        return Some(*code);
    }
    Some(match value.to_ascii_lowercase().as_str() {
        "ger" | "deu" | "deutsch" => "DE",
        "ara" | "العربية" => "AR",
        "eng" => "EN",
        "fre" | "fra" => "FR",
        "spa" => "ES",
        "ita" => "IT",
        "por" => "PT",
        "pol" => "PL",
        _ => return None,
    })
}

pub(crate) fn name(value: &str) -> &str {
    if value.trim().is_empty() {
        return "Unknown language";
    }
    code(value)
        .and_then(|id| SUPPORTED.iter().find(|(c, _)| *c == id))
        .map_or(value, |(_, name)| *name)
}

// A local file may carry an explicit language suffix. Use this for display only,
// never to choose partners, set a search filter, or infer a language from dialogue.
pub(crate) fn file_code(path: &Path) -> Option<&'static str> {
    let stem = path.file_stem()?.to_str()?;
    let (base, tag) = if let Some(bracket) = stem.strip_suffix(']') {
        bracket.rsplit_once('[')?
    } else {
        stem.rsplit_once('.')?
    };
    if base.trim().is_empty()
        || !(2..=3).contains(&tag.len())
        || !tag.bytes().all(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    // A bilingual suffix such as .de.ar.srt cannot identify a single track.
    if base
        .rsplit_once('.')
        .is_some_and(|(_, prev)| code(prev).is_some())
    {
        return None;
    }
    code(tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_codes_round_trip_and_aliases_do_not_get_truncated() {
        for (id, label) in SUPPORTED {
            assert_eq!(id.len(), 2);
            assert!(id.bytes().all(|b| b.is_ascii_uppercase()));
            assert_eq!(name(&id.to_lowercase()), label);
            assert_eq!(code(label), Some(id));
        }
        for (alias, id) in [
            ("deu", "DE"),
            ("ger", "DE"),
            ("Ara", "AR"),
            ("العربية", "AR"),
            ("fre", "FR"),
            ("fra", "FR"),
            ("spa", "ES"),
        ] {
            assert_eq!(code(alias), Some(id));
        }
        assert_eq!(code("unknown"), None);
        assert_eq!(code("xx"), None);
        assert_eq!(name(""), "Unknown language");
    }

    #[test]
    fn local_language_requires_a_single_explicit_suffix() {
        for (file, id) in [
            ("Morning.ar.srt", "AR"),
            ("film.DE.srt", "DE"),
            ("Show_track9_[ger].srt", "DE"),
            ("Film.ENG.srt", "EN"),
        ] {
            assert_eq!(file_code(Path::new(file)), Some(id));
        }
        for file in [
            "It.srt",
            "Film.de.ar.srt",
            "Unknown.srt",
            "Movie.DE.1080p.srt",
            "Film.S01E01.srt",
            "Film.zz.srt",
        ] {
            assert_eq!(file_code(Path::new(file)), None);
        }
    }
}
