//! Local SDH recognition. Match a complete description, never an arbitrary
//! substring such as "rain" in dialogue. Cleanup only erases recognized spans.
use std::{borrow::Cow, ops::Range};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Dialogue,
    Sound,
    Music,
}

#[derive(Clone, Debug)]
pub(crate) struct Detection {
    pub kind: Kind,
    pub speaker: Option<String>,
}

use Kind::{Dialogue, Music, Sound};

fn direction(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

fn edge(c: char) -> bool {
    c.is_whitespace() || direction(c)
}

fn key(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars().flat_map(char::to_lowercase) {
        if direction(c) || matches!(c, '\u{0640}' | '\u{064b}'..='\u{065f}' | '\u{0670}') {
            continue;
        }
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            '’' => '\'',
            'é' | 'è' | 'ê' => 'e',
            'à' => 'a',
            _ => c,
        });
    }
    out
}

fn cut<'a>(s: &'a str, prefixes: &[&str], suffixes: &[&str]) -> &'a str {
    let s = prefixes.iter().find_map(|p| s.strip_prefix(p)).unwrap_or(s);
    suffixes.iter().find_map(|p| s.strip_suffix(p)).unwrap_or(s)
}

// Different languages put modifiers on different sides of a description.
// Keep both sides bounded. Unrecognized continuations may be spoken words.
#[rustfmt::skip]
fn description(raw: &str, wrapped: bool) -> Option<Kind> {
    if raw.len() > 320 { return None; }
    let normalized = key(raw.trim().trim_end_matches(['.', '…']));
    let s = normalized.as_str();
    if s.is_empty() { return None; }
    let arabic = cut(s, &["يسمع صوت ", "يسمع ", "صوت ", "اصوات "], &[" في الخلفية", " من بعيد", " في الخارج"]);
    let music = cut(arabic, &["تستمر ", "تبدا ", "تتوقف "], &[" هادئة", " حماسية", " صاخبة", " حزينة", " تصويرية", " مشوقة", " مخيفة", " رومانسية", " خلفية", " تتصاعد", " تتلاشى", " تعزف", " مستمرة"]);
    if matches!(music, "موسيقى" | "موسيقي" | "الموسيقى" | "غناء" | "عزف موسيقى" | "اغنية") {
        return Some(Music);
    }
    let latin = cut(s, &["soft ", "loud ", "distant ", "quiet ", "faint ", "heavy ", "light ", "lautes ", "leises ", "laute ", "leise ", "entferntes "],
        &[" in the distance", " in background", " in the background", " loudly", " softly", " im hintergrund", " in der ferne", " au loin", " en fond"]);
    let music = cut(latin,
        &["background ", "dramatic ", "upbeat ", "ominous ", "tense ", "sad ", "gentle ", "instrumental ", "suspenseful ", "theme ", "piano ", "dramatische ", "spannende ", "traurige ", "ruhige ", "fröhliche ", "sanfte "],
        &[" plays", " playing", " starts", " stops", " swells", " continues", " fades", " fades out", " spielt", " erklingt", " setzt ein", " verklingt", " douce", " de fond", " triste", " dramatique", " entrainante", " s'arrête"]);
    if matches!(music, "music" | "singing" | "musik" | "hintergrundmusik" | "gesang" | "musique" | "chant") {
        return Some(Music);
    }
    if wrapped && s.split_whitespace().count()<=6 {
        if let Some((actor,language))=s.split_once(" speaks "){
            if matches!(actor,"man"|"woman"|"girl"|"boy"|"announcer") && language.split_whitespace().count()==1{return Some(Sound)}
        }
        if s.ends_with(" musik") || s.ends_with(" music playing") || s.ends_with(" music") {return Some(Music)}
        if [" trommeln"," pochen"," rattern"," growl"," rumbling"," knurren"," dröhnen"," rauschen"," keuchen"," schluchzen"," stöhnen"," seufzt"," keucht"," lacht"," flüstert"," thumping"," gasps"," sighs"].iter().any(|suffix|s.ends_with(suffix)){return Some(Sound)}
    }
    if wrapped && matches!(s, "song" | "chanson" | "lied" | "sings" | "singt" | "يغني" | "تغني" | "chante") {
        return Some(Music);
    }
    if matches!(arabic,
        "ضحك" | "ضحكات" | "ضحك الجمهور" | "تصفيق" | "تصفيق الجمهور" | "صفير" | "صراخ" |
        "بكاء" | "بكاء طفل" | "تنهد" | "تنهدات" | "انين" | "سعال" | "تنفس" | "تنفس ثقيل" |
        "خطوات" | "خطوات اقدام" | "وقع اقدام" | "وقع خطوات" | "طرق الباب" | "طرق على الباب" |
        "دق الباب" | "دق على الباب" | "فتح الباب" | "اغلاق الباب" | "جرس الباب" | "رنين جرس الباب" | "فتح باب" | "اغلاق باب" | "دقات الباب" |
        "رنين الهاتف" | "رنين هاتف" | "الهاتف يرن" | "رنين الجرس" | "رنين جرس" |
        "اطلاق نار" | "اطلاق النار" | "اطلاق رصاص" | "اطلاق الرصاص" | "طلقات نارية" | "انفجار" |
        "نباح" | "نباح كلب" | "مواء قطة" | "زقزقة العصافير" | "تغريد الطيور" |
        "هدير المحرك" | "بوق سيارة" | "صفارة انذار" | "حفيف الاشجار" | "دوي الرعد" |
        "هطول المطر" | "هدير الامواج" | "تحطم زجاج" | "تحطم الزجاج" | "صرير الباب"
    ) || ((wrapped || arabic != s) && matches!(arabic,
        "المطر" | "مطر" | "الرعد" | "رعد" | "امطار" | "الامطار" | "الرياح" | "رياح" | "الماء" | "ماء" | "الامواج" |
        "جرس" | "صوت" | "الهاتف" | "الجرس" | "الباب" | "سيارة" | "محرك" | "محرك سيارة" | "الرصاص" |
        "ضحكة" | "الضحك" | "التصفيق" | "البكاء" | "يضحك" | "تضحك" | "يتنهد" | "تتنهد" | "يبكي" | "تبكي"
    )) { return Some(Sound); }
    let sound = cut(latin, &["sound of ", "sounds of ", "bruit de la ", "bruit de ", "bruits de ", "bruit d'une ", "bruit d'un "], &[]);
    if matches!(sound,
        "applause" | "clapping" | "cheering" | "laughter" | "laughing" | "laughs" | "chuckles" |
        "audience laughs" | "audience laughter" | "crowd cheering" | "crowd cheers" | "sobbing" |
        "sighs" | "sighing" | "gasps" | "gasping" | "coughs" | "coughing" | "screaming" |
        "screams" | "crying" | "baby crying" | "breathing heavily" | "footsteps" | "footsteps approaching" |
        "door slams" | "door slams shut" | "door slamming" | "door opens" | "door closes" | "door creaks" | "door closing" | "door opening" |
        "knocking" | "knocking on door" | "knocking on the door" | "knock on door" | "doorbell rings" |
        "phone rings" | "phone ringing" | "doorbell ringing" | "telephone rings" | "telephone ringing" | "alarm rings" |
        "glass breaks" | "glass shatters" | "glass breaking" | "gunshot" | "gunshots" | "gunfire" |
        "dog barks" | "dog barking" | "birds chirping" | "birds singing" | "engine starts" |
        "car horn" | "tires screeching" | "siren wailing" | "thunder rumbles" | "thunder rumbling" |
        "rain falling" | "rain pattering" | "wind howling" | "wind blowing" |
        "applaus" | "beifall" | "klatschen" | "lachen" | "gelächter" | "publikum lacht" |
        "schluchzen" | "seufzen" | "seufzt" | "husten" | "hustet" | "räuspern" | "schritte" |
        "tür knallt" | "tür knallt zu" | "tür fällt zu" | "tür fällt ins schloss" | "tür öffnet sich" | "tür schließt sich" |
        "tür wird geöffnet" | "tür wird geschlossen" | "tür quietscht" | "klopfen" | "klopfen an der tür" |
        "telefon klingelt" | "handy klingelt" | "türklingel" | "telefonklingeln" | "klingeln" |
        "hund bellt" | "hundegebell" | "vogelgezwitscher" | "türklopfen" | "tür schlägt zu" | "regengeräusch" | "regen prasselt" |
        "donner grollt" | "donnergrollen" | "wind heult" | "schüsse" | "glas zerbricht" |
        "applaudissements" | "rires" | "eclats de rire" | "sanglots" | "pleurs" | "soupirs" |
        "porte claque" | "une porte claque" | "la porte claque" | "porte qui claque" | "la porte s'ouvre" | "la porte se ferme" | "une porte se ferme" |
        "coups a la porte" | "on frappe a la porte" | "telephone sonne" | "le telephone sonne" |
        "sonnerie de telephone" | "sonnerie du telephone" | "aboiements" | "coups de feu" | "coup de feu" |
        "roulement de tonnerre"
    ) || ((wrapped || latin != s || sound != latin) && matches!(sound,
        "rain" | "thunder" | "wind" | "waves" | "water" | "door" | "bang" | "crash" | "sigh" |
        "breathing" | "noise" | "explosion" | "siren" | "bell" | "ringing" | "shouting" | "whispers" |
        "lacht" | "weint" | "schreit" | "regen" | "donner" | "windgeräusch" | "knall" | "schuss" |
        "pluie" | "vent" | "tonnerre" | "pas" | "porte" | "moteur" | "soupir" | "rire" | "cri"
    )) { return Some(Sound); }
    None
}

fn bracket(text: &str) -> Option<(&str, &str)> {
    let end = match text.chars().next()? {
        '[' => ']',
        '(' => ')',
        '【' => '】',
        '（' => '）',
        _ => return None,
    };
    let start = end.len_utf8();
    let (n, c) = text[start..]
        .char_indices()
        .take(128)
        .find(|(_, c)| "[]()【】（）".contains(*c))?;
    (c == end).then(|| (&text[start..start + n], &text[start + n + end.len_utf8()..]))
}

// Names can be capitalized or in scripts without case. Require a clear
// delimiter and actual dialogue, excluding common headings and sentence leads.
pub(super) fn language_indicator(text: &str) -> Option<&str> {
    for chunk in text.split(['[', '(']) {
        if let Some((hint, _)) = chunk.split_once([']', ')']) {
            if hint.len() > 80 {
                continue;
            }
            let hint = hint.trim();
            let lower = hint.to_lowercase();
            if lower.starts_with("in ") || lower.starts_with("auf ") || lower.starts_with("باللغة ")
            {
                return Some(hint);
            }
            if let Some((_, tail)) = hint.split_once(" in ") {
                return hint.get(hint.len() - tail.len() - 3..);
            }
        }
    }
    None
}
fn speaker(text: &str) -> Option<(&str, &str)> {
    let pair = bracket(text);
    let (name, tail) = if let Some((name, rest)) = pair {
        (name, rest.trim_start_matches(edge))
    } else {
        let n = text
            .char_indices()
            .take(48)
            .find(|(_, c)| matches!(c, ':' | '：'))?
            .0;
        (&text[..n], &text[n..])
    };
    let name = name.trim_matches(edge);
    let name = if let Some((head, _)) = name
        .split_once(['[', '('])
        .filter(|(_, t)| language_indicator(t).is_some())
    {
        head.trim()
    } else if pair.is_some() {
        name.split_once(" in ")
            .or_else(|| name.split_once(" IN "))
            .map_or(name, |(head, _)| head)
    } else {
        name
    };
    let after_colon = tail.strip_prefix([':', '：']);
    let body = after_colon.unwrap_or(tail).trim_start_matches(edge);
    if name.is_empty()
        || name.len() > 96
        || body.is_empty()
        || body.starts_with(['/', ':'])
        || name.split_whitespace().count() > 3
        || description(name, true).is_some()
    {
        return None;
    }
    let lower = key(name);
    if lower.starts_with("in ") || lower.starts_with("auf ") || lower.starts_with("باللغة ") {
        return None;
    }
    if lower.chars().count() == 1 && (after_colon.is_none() || lower == "i") {
        return None;
    }
    if after_colon.is_none() && !body.starts_with(|c: char| c.is_uppercase() || !c.is_ascii()) {
        // Do not turn bracketed corrections in a sentence into speaker labels.
        if name.chars().any(char::is_lowercase) {
            return None;
        }
    }
    if matches!(
        lower.as_str(),
        "i" | "me"
            | "we"
            | "you"
            | "he"
            | "she"
            | "it"
            | "yes"
            | "no"
            | "ok"
            | "hello"
            | "hi"
            | "help"
            | "please"
            | "stop"
            | "maybe"
            | "inaudible"
            | "indistinct"
            | "unintelligible"
            | "unverständlich"
            | "sic"
            | "note"
            | "attention"
            | "warning"
            | "look"
            | "listen"
            | "time"
            | "today"
            | "tomorrow"
            | "yesterday"
            | "date"
            | "location"
            | "chapter"
            | "title"
            | "subtitle"
            | "subtitles"
            | "translation"
            | "answer"
            | "question"
            | "example"
            | "remember"
            | "important"
            | "achtung"
            | "warnung"
            | "hinweis"
            | "beispiel"
            | "zeit"
            | "frage"
            | "antwort"
            | "exemple"
            | "voici"
            | "reponse"
            | "traduction"
            | "ملاحظة"
            | "تحذير"
            | "تنبيه"
            | "الوقت"
            | "الساعة"
            | "المكان"
            | "مثال"
            | "ترجمة"
            | "سؤال"
            | "الجواب"
            | "الاجابة"
            | "قال"
            | "قلت"
    ) {
        return None;
    }
    let first = lower.split_whitespace().next()?;
    let role = matches!(
        first,
        "man"
            | "woman"
            | "boy"
            | "girl"
            | "child"
            | "narrator"
            | "voice"
            | "announcer"
            | "speaker"
            | "radio"
            | "tv"
            | "male"
            | "female"
            | "frau"
            | "mann"
            | "kind"
            | "stimme"
            | "erzähler"
            | "erzählerin"
            | "sprecher"
            | "sprecherin"
            | "homme"
            | "femme"
            | "enfant"
            | "narrateur"
            | "narratrice"
            | "voix"
            | "رجل"
            | "الرجل"
            | "امراة"
            | "المراة"
            | "طفل"
            | "الطفل"
            | "الراوي"
            | "الراوية"
            | "المتحدث"
            | "مذيع"
            | "المذيع"
            | "فتاة"
    );
    for (i, word) in name.split_whitespace().enumerate() {
        if i > 0 && role && word.chars().all(char::is_numeric) {
            continue;
        }
        let first = word.chars().next()?;
        let arabic = ('\u{0621}'..='\u{06ff}').contains(&first);
        if !first.is_alphabetic()
            || !(role || first.is_uppercase() || (arabic && after_colon.is_some()))
            || !word.chars().all(|c| {
                c.is_alphabetic() || matches!(c, '.' | '-' | '\'' | '’' | '\u{064b}'..='\u{065f}')
            })
        {
            return None;
        }
    }
    Some((name, body))
}

fn note(c: char) -> bool {
    matches!(c, '♪' | '♫' | '♬' | '♩' | '🎵' | '🎶')
}

fn merge(kind: &mut Option<Kind>, next: Kind) {
    *kind = Some(match *kind {
        Some(k) if k != next => Dialogue,
        _ => next,
    });
}

#[derive(Default)]
struct Line<'a> {
    kind: Option<Kind>,
    has_dialogue: bool,
    label: Option<(&'a str, Range<usize>)>,
    spans: Vec<(Kind, Range<usize>)>,
}

fn inspect(line: &str) -> Line<'_> {
    let mut result = Line::default();
    let mut body = line.trim_start_matches(edge);
    if let Some(rest) = body.strip_prefix(['-', '–', '—']) {
        body = rest.trim_start_matches(edge);
    }
    if let Some((name, rest)) = speaker(body) {
        result.label = Some((name, line.len() - body.len()..line.len() - rest.len()));
        body = rest;
    }
    let start = line.len() - body.len();
    let body = body.trim_end_matches(edge);
    if result.label.is_none() {
        if let Some(kind) = description(body, false) {
            result.kind = Some(kind);
            result.spans.push((kind, start..start + body.len()));
            return result;
        }
    }
    let mut cursor = 0;
    let mut last = 0;
    while let Some(c) = body[cursor..].chars().next() {
        let rest = &body[cursor..];
        let (kind, len) = if let Some((inner, suffix)) = bracket(rest) {
            (description(inner, true), rest.len() - suffix.len())
        } else if note(c) {
            let next = &rest[c.len_utf8()..];
            if let Some((end, close)) = next.char_indices().find(|(_, x)| note(*x)) {
                (Some(Music), c.len_utf8() + end + close.len_utf8())
            } else if cursor == 0 {
                // A leading music note also marks a line of sung lyrics.
                (Some(Music), rest.len())
            } else {
                break;
            }
        } else {
            cursor += c.len_utf8();
            continue;
        };
        if let Some(kind) = kind {
            if !body[last..cursor].trim_matches(edge).is_empty() {
                result.has_dialogue = true;
            }
            merge(&mut result.kind, kind);
            result
                .spans
                .push((kind, start + cursor..start + cursor + len));
            last = cursor + len;
        }
        cursor += len;
    }
    if !body[last..].trim_matches(edge).is_empty() {
        result.has_dialogue = true;
    }
    if result.has_dialogue {
        result.kind = Some(Dialogue);
    }
    result
}

// Keep source tags separate from the byte ranges being classified. Reusing the
// raw tag, rather than reformatting the entire cue, preserves original colors,
// styling across line breaks, and position markers on a removed first line.
struct Tag<'a> {
    at: usize,
    raw: &'a str,
    name: &'a str,
    closing: bool,
}

fn markup(text: &str) -> (Cow<'_, str>, Vec<Tag<'_>>) {
    let mut tags = Vec::new();
    let mut plain = String::new();
    let mut last = 0;
    for (i, c) in text.match_indices(['<', '{']) {
        if i < last {
            continue;
        }
        let rest = &text[i..];
        let end = if c == "<" { b'>' } else { b'}' };
        let Some(n) = rest.bytes().take(128).position(|x| x == end) else {
            continue;
        };
        let raw = &rest[..=n];
        let inner = raw[1..n].trim();
        let closing = inner.starts_with('/');
        let name = if c == "<" {
            let Some(name) = inner.trim_start_matches('/').split_whitespace().next() else {
                continue;
            };
            let simple = ["b", "i", "u", "font", "s"]
                .iter()
                .any(|tag| inner.trim_start_matches('/').eq_ignore_ascii_case(tag));
            let color = name.eq_ignore_ascii_case("font") && !closing && inner.contains('=');
            if !(simple || color) || inner.contains('<') {
                continue;
            }
            name
        } else if inner.starts_with('\\') && !inner.contains('{') {
            ""
        } else {
            continue;
        };
        plain.push_str(&text[last..i]);
        tags.push(Tag {
            at: plain.len(),
            raw,
            name,
            closing,
        });
        last = i + n + 1;
    }
    if tags.is_empty() {
        return (Cow::Borrowed(text), tags);
    }
    plain.push_str(&text[last..]);
    (Cow::Owned(plain), tags)
}

pub(crate) fn detect(text: &str) -> Detection {
    let (plain, _) = markup(text);
    let mut kind = None;
    let mut speaker: Option<&str> = None;
    let mut multiple = false;
    for line in plain.lines() {
        let row = inspect(line);
        if let Some(k) = row.kind {
            merge(&mut kind, k);
        }
        if let Some((name, _)) = row.label {
            if let Some(previous) = speaker {
                multiple |= !previous.eq_ignore_ascii_case(name);
            } else {
                speaker = Some(name);
            }
        }
    }
    Detection {
        kind: kind.unwrap_or(Dialogue),
        speaker: if multiple {
            None
        } else {
            speaker.map(str::to_owned)
        },
    }
}

fn render(plain: &str, tags: &[Tag<'_>], skip: &[bool]) -> String {
    let mut out = String::new();
    let mut tags = tags.iter().peekable();
    let mut stack = Vec::new();
    for (i, c) in plain
        .char_indices()
        .map(|(i, c)| (i, Some(c)))
        .chain([(plain.len(), None)])
    {
        while let Some(t) = tags.next_if(|t| t.at == i) {
            if !t.name.is_empty() {
                if !t.closing {
                    stack.push((t.name, out.len(), t.raw.len()));
                } else if let Some(&(name, at, len)) = stack.last() {
                    if t.name.eq_ignore_ascii_case(name) {
                        stack.pop();
                        if out.len() == at + len {
                            out.truncate(at); // A formatting pair around only removed text.
                            continue;
                        }
                    }
                }
            }
            out.push_str(t.raw);
        }
        if let Some(c) = c {
            if !skip[i] {
                out.push(c);
            }
        }
    }
    out
}

pub(crate) fn clean(text: &str, sounds: bool, music: bool, labels: bool) -> String {
    if !(sounds || music || labels) {
        return text.to_owned();
    }
    let (plain, tags) = markup(text);
    let mut skip = vec![false; plain.len()];
    let mut at = 0;
    let mut last = 0;
    for raw in plain.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        let row = inspect(line);
        let selected = |kind| (sounds && kind == Sound) || (music && kind == Music);
        let mask = &mut skip[at..at + raw.len()];
        if !row.has_dialogue && !row.spans.is_empty() && row.spans.iter().all(|(k, _)| selected(*k))
        {
            mask.fill(true);
        } else {
            if let Some((_, range)) = row.label.filter(|_| labels) {
                mask[range].fill(true);
            }
            for (k, r) in row.spans {
                if !selected(k) {
                    continue;
                }
                let tail = line[r.end..].trim_start_matches(char::is_whitespace);
                let mut start = r.start;
                let end = line.len() - tail.len();
                if tail.is_empty() || tail.starts_with(['.', ',', '!', '?', '،', '؟', '…']) {
                    start = line[..start].trim_end_matches(char::is_whitespace).len();
                }
                mask[start..end].fill(true);
            }
            last = at + line.len();
        }
        at += raw.len();
    }
    if !skip.iter().any(|v| *v) {
        return text.to_owned();
    }
    if last == 0 {
        return String::new();
    }
    skip[last..].fill(true);
    render(&plain, &tags, &skip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbracketed_arabic_descriptions() {
        for s in [
            "صوت المطر",
            "صوت الرعد",
            "رنين الهاتف",
            "صوت خطوات",
            "صوت طرق على الباب",
            "صوت إغلاق الباب",
            "صوت بكاء طفل",
            "يُسْمَعُ صَوْتُ الْمَطَرِ",
            "صـوت المطر في الخلفية",
            "صوت إطلاق النار",
            "ضحك",
            "صوت الرياح",
            "صوت الـمطر.",
            "\u{200f}صوت المطر\u{200f}",
        ] {
            assert_eq!(detect(s).kind, Sound, "{s}");
            assert_eq!(clean(s, true, false, false), "", "{s}");
            assert_eq!(clean(s, false, true, true), s);
        }
    }

    #[test]
    fn other_locales_and_wrappers() {
        for s in [
            "Tür fällt ins Schloss",
            "[Tür fällt zu]",
            "[Tür schlägt zu]",
            "APPLAUS",
            "Regen prasselt",
            "Schritte",
            "Telefon klingelt",
            "Leises Lachen",
            "Tür knallt zu",
            "sound of rain",
            "door slams",
            "Phone ringing",
            "Dog barking",
            "Footsteps",
            "distant thunder",
            "Bruit de pluie",
            "BRUIT DE PAS",
            "Bruit de la pluie",
            "Le téléphone sonne",
            "La porte claque",
            "Rires",
            "Applaudissements",
            "[Thunder]",
            "(lacht)",
            "【wind】",
            "（صوت المطر）",
            "[يضحك]",
            "- [LOUD BANG]",
            "[Door slams] [footsteps]",
        ] {
            assert_eq!(detect(s).kind, Sound, "{s}");
            assert_eq!(clean(s, true, false, false), "", "{s}");
        }
    }

    #[test]
    fn distinct_music() {
        for s in [
            "[MUSIC PLAYING]",
            "Soft music",
            "Dramatic music swells",
            "♪ Words ♪",
            "♫",
            "🎶",
            "♪ Lyrics",
            "موسيقى هادئة",
            "صوت الموسيقى",
            "موسيقى تصويرية",
            "Musik",
            "Musik spielt",
            "(Spannende Musik)",
            "musique douce",
            "[musique de fond]",
            "♪\n♫",
        ] {
            assert_eq!(detect(s).kind, Music, "{s}");
            assert_eq!(clean(s, true, false, true), s);
            assert_eq!(clean(s, false, true, false), "");
        }
    }

    #[test]
    fn ordinary_dialogue_and_unknown_brackets_are_never_deleted() {
        for s in [
            "I hear footsteps.",
            "I love music",
            "The door slams when there's a draft.",
            "Who is laughing?",
            "Rain",
            "Rain?",
            "Door",
            "Silence!",
            "Look at this ♪",
            "Don't [ever] do that.",
            "I (really) mean it",
            "[I] want that",
            "[whichever] one",
            "[2026]",
            "[Unknown words]",
            "(We are fine.)",
            "(Ich bin hier)",
            "[DO NOT GO]",
            "[inaudible] I agree.",
            "Yes: I will.",
            "Note: important",
            "Time: 9:15",
            "https://example.com",
            "16:30",
            "Je veux de la musique.",
            "Ich höre Schritte.",
            "Das ist Musik für mich.",
            "أحب صوت المطر",
            "صوت المطر جميل.",
            "صوت المطر؟",
            "هذا صوت الباب",
            "موسيقى جميلة في المنزل",
            "ملاحظة: لا تذهب",
            "الوقت: ٨:٠٠",
            "بكاء الطفل يزعجني",
            "عمر يحب المطر",
            "<please stay>",
            "<i>Music makes me happy.</i>",
        ] {
            let d = detect(s);
            assert_eq!(d.kind, Dialogue, "{s}");
            assert!(d.speaker.is_none(), "{s}");
            assert_eq!(clean(s, true, true, true), s, "{s}");
        }
    }

    #[test]
    fn speaker_prefixes_keep_the_original_name() {
        for (s, speaker, rest) in [
            ("JOHN: Hello", "JOHN", "Hello"),
            ("[JOHN] Hello", "JOHN", "Hello"),
            ("[Sarah]: Hi.", "Sarah", "Hi."),
            ("(Mann) Hallo!", "Mann", "Hallo!"),
            ("Erzählerin: Abend.", "Erzählerin", "Abend."),
            ("- Anne-Marie : Bonjour", "Anne-Marie", "- Bonjour"),
            ("— Dr. Müller: Gut.", "Dr. Müller", "— Gut."),
            ("أَحْمَد: مرحباً", "أَحْمَد", "مرحباً"),
            ("- محمد علي: كيف حالك؟", "محمد علي", "- كيف حالك؟"),
            ("[الراوي] وفي المساء", "الراوي", "وفي المساء"),
            ("Speaker 2: Hello", "Speaker 2", "Hello"),
            ("Jean：Oui.", "Jean", "Oui."),
        ] {
            let d = detect(s);
            assert_eq!(d.kind, Dialogue, "{s}");
            assert_eq!(d.speaker.as_deref(), Some(speaker), "{s}");
            assert_eq!(clean(s, true, true, false), s, "{s}");
            assert_eq!(clean(s, false, false, true), rest, "{s}");
        }
    }

    #[test]
    fn no_single_speaker_for_a_conversation() {
        let s = "- ANNA: Hi!\n- BEN: Hello.";
        assert_eq!(detect(s).speaker, None);
        assert_eq!(clean(s, false, false, true), "- Hi!\n- Hello.");
        assert_eq!(
            detect("ANNA: Hi!\nAnna: Wait.").speaker.as_deref(),
            Some("ANNA")
        );
    }

    #[test]
    fn mixed_cues_and_inline_cleanup_are_independent() {
        let s = "[Rain]\nSARAH: [sighs] It stopped.\n♪ Music ♪";
        assert_eq!(detect(s).kind, Dialogue);
        assert_eq!(detect(s).speaker.as_deref(), Some("SARAH"));
        assert_eq!(clean(s, false, false, false), s);
        assert_eq!(
            clean(s, true, false, false),
            "SARAH: It stopped.\n♪ Music ♪"
        );
        assert_eq!(
            clean(s, false, true, false),
            "[Rain]\nSARAH: [sighs] It stopped."
        );
        assert_eq!(
            clean(s, false, false, true),
            "[Rain]\n[sighs] It stopped.\n♪ Music ♪"
        );
        assert_eq!(clean(s, true, true, true), "It stopped.");
        for (input, keep) in [
            ("صوت المطر\nانتظر لحظة.", "انتظر لحظة."),
            ("[صوت المطر] انتظر لحظة.", "انتظر لحظة."),
            ("صوت إغلاق الباب\nانتظر لحظة.", "انتظر لحظة."),
            ("Hello [laughs] there!", "Hello there!"),
            ("Hi [door slams]!", "Hi!"),
            ("Hi. [door slams]", "Hi."),
            ("♪ Words ♪ Then what?", "Then what?"),
            ("Is it?\r\n[door slams]\r\nYes.", "Is it?\r\nYes."),
            ("[Bruit de pluie]\nBonjour\n[Musique]", "Bonjour"),
            ("[rain] [music]", ""),
        ] {
            assert_eq!(detect(input).kind, Dialogue, "{input}");
            assert_eq!(clean(input, true, true, true), keep, "{input}");
        }
    }

    #[test]
    fn retains_raw_styles_alignment_and_cross_line_markup() {
        for (input, keep) in [
            ("<i>[rain]</i>\n<u>Hi.</u>", "<u>Hi.</u>"),
            ("<i>[rain]\nHi.</i>", "<i>Hi.</i>"),
            ("<i>Hi.\n[footsteps]</i>", "<i>Hi.</i>"),
            ("<b>MARY:</b> <i>Hi.</i>", "<i>Hi.</i>"),
            ("<b>MARY: <i>Hi.</i></b>", "<b><i>Hi.</i></b>"),
            (
                "{\\an7}<i>[rain]</i>\n<font color='#00ff00'>أحمد: انتظر</font>",
                "{\\an7}<font color='#00ff00'>انتظر</font>",
            ),
            ("<U>Hi</U> <b>(lacht)</b>", "<U>Hi</U>"),
            ("<i>[unknown] what?</i>", "<i>[unknown] what?</i>"),
            (
                "<i>Warte</i> [music] <b>kurz</b>",
                "<i>Warte</i> <b>kurz</b>",
            ),
        ] {
            assert_eq!(detect(input).kind, Dialogue, "{input}");
            assert_eq!(clean(input, true, true, true), keep, "{input}");
        }
        let all = "{\\an1}<font color=\"red\"><i>صوت المطر</i></font>";
        assert_eq!(detect(all).kind, Sound);
        assert_eq!(clean(all, true, false, false), "");
    }

    #[test]
    fn malformed_or_oversized_input_keeps_unrecognized_text() {
        for s in ["", "<", "(music", "[rain)", "[", "]", "<i", "{\\", "[["] {
            assert_eq!(clean(s, true, true, true), s);
        }
        let huge = "[".repeat(65_536);
        assert_eq!(clean(&huge, true, true, true), huge);
    }
}
