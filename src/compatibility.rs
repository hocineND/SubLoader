//! Release clues are estimates only. Never change which result a download ID identifies.
use crate::{
    model::{Media, Subtitle},
    result_tree,
};
pub type Reference = (String, String, Option<(u32, u32)>);
pub fn tags(name: &str) -> Vec<&'static str> {
    let raw = name
        .to_ascii_lowercase()
        .replace("web-dl", "webdl")
        .replace("blu-ray", "bluray")
        .replace("web-rip", "webrip")
        .replace("5.1", "51")
        .replace("7.1", "71");
    let words = raw
        .split(|c: char| !c.is_alphanumeric())
        .collect::<Vec<_>>();
    let mut out = vec![];
    for w in words {
        let tag = match w {
            "webdl" => "WEB-DL",
            "webrip" => "WEBRip",
            "bluray" | "bdrip" | "bdremux" => "BluRay",
            "hdtv" => "HDTV",
            "dvd" | "dvdrip" => "DVD",
            "nf" | "netflix" => "Netflix",
            "hmax" | "hbo" => "HBO Max",
            "amzn" => "Amazon",
            "dsnp" => "Disney+",
            "atvp" => "Apple TV",
            "extended" => "Extended",
            "theatrical" => "Theatrical",
            "directors" => "Director's cut",
            "unrated" => "Unrated",
            "x264" | "h264" | "avc" => "H.264",
            "x265" | "h265" | "hevc" => "HEVC",
            "av1" => "AV1",
            "2160p" | "4k" => "2160p",
            "1080p" => "1080p",
            "720p" => "720p",
            "hdr" | "hdr10" => "HDR",
            "dv" => "Dolby Vision",
            "ddp51" | "eac351" => "DDP 5.1",
            "dd51" => "DD 5.1",
            "atmos" => "Atmos",
            "dts" => "DTS",
            "aac" => "AAC",
            "sdh" | "cc" => "SDH",
            "forced" => "Forced",
            _ => continue,
        };
        if !out.contains(&tag) {
            out.push(tag)
        }
    }
    out
}
#[derive(Default, Clone)]
pub struct Rating(pub i32, pub String);
impl Rating {
    pub fn label(&self) -> &'static str {
        match self.0 {
            90.. => "Excellent",
            65.. => "Very good",
            1.. => "Possible",
            0 => "Unknown",
            _ => "Poor",
        }
    }
}
pub fn reference(release: &str, details: &str) -> String {
    let mut name = release.to_owned();
    for line in details
        .lines()
        .filter(|s| s.starts_with("FPS · ") || s.starts_with("Duration · "))
    {
        name.push('\n');
        name.push_str(line);
    }
    name
}
fn measurement(details: &str, tag: &str) -> Option<f64> {
    let value = details.lines().find_map(|line| line.strip_prefix(tag))?;
    let n = value
        .split(':')
        .try_fold(0., |acc, x| Some(acc * 60. + x.trim().parse::<f64>().ok()?))?;
    (n.is_finite() && n > 0.).then_some(n)
}
pub fn rate(reference: &str, episode: Option<(u32, u32)>, sub: &Subtitle) -> Rating {
    let details = reference;
    let reference = reference
        .lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches("sub-");
    let title = format!("{} {}", sub.release_name, sub.name);
    if sub.rank_conflict || result_tree::conflict(sub).is_some() {
        return Rating(-1, "Conflicting release information".into());
    }
    if let Some((s, e)) = episode {
        match result_tree::classify(sub) {
            Some((a, result_tree::Group::Episode(b))) if (a, b) == (s, e) => (),
            Some((_, result_tree::Group::Episode(_))) => {
                return Rating(-1, "Different episode".into())
            }
            _ => return Rating(0, "Episode unconfirmed".into()),
        }
    }
    if sub.media == Media::Movie && result_tree::parse_name(reference).is_some() {
        return Rating(-1, "Movie and series conflict".into());
    }
    let a = tags(reference);
    let b = tags(&title);
    let mut score = 0;
    let mut notes = vec![];
    for (group, weight) in [
        (
            &["Extended", "Theatrical", "Director's cut", "Unrated"][..],
            45,
        ),
        (&["WEB-DL", "BluRay", "WEBRip", "HDTV", "DVD"][..], 40),
        (
            &["Netflix", "HBO Max", "Amazon", "Disney+", "Apple TV"][..],
            32,
        ),
        (&["1080p", "2160p", "720p"][..], 3),
        (&["HEVC", "H.264", "AV1"][..], 3),
        (&["DDP 5.1", "DD 5.1", "AAC", "DTS"][..], 2),
    ] {
        let find = |tags: &[&'static str]| tags.iter().copied().find(|t| group.contains(t));
        if let (Some(x), Some(y)) = (find(&a), find(&b)) {
            if x == y {
                score += weight;
                notes.push(format!("Same {x}"))
            } else if weight >= 32 {
                notes.push(format!("{x} vs {y}"));
                if weight == 45 {
                    return Rating(-1, notes.join(" · "));
                }
                score -= 20;
            }
        }
    }
    for (tag, tolerance, weight) in [("FPS · ", 0.03, 20), ("Duration · ", 2., 24)] {
        if let Some((x, y)) = measurement(details, tag).zip(measurement(&sub.metadata, tag)) {
            if (x - y).abs() <= tolerance {
                score += weight;
                notes.push(format!("Same {}", tag.trim_end_matches(" · ")));
            } else {
                notes.push(format!("{tag}{x} vs {y}"));
                return Rating(-1, notes.join(" · "));
            }
        }
    }
    let release = if sub.release_name.is_empty() {
        &sub.name
    } else {
        &sub.release_name
    };
    if let (Ok(x), Ok(y)) = (
        crate::video::parse(reference),
        crate::video::parse(release.trim_start_matches("sub-")),
    ) {
        if x.year.zip(y.year).is_some_and(|(a, b)| a != b) {
            return Rating(-1, "Different release year".into());
        }
        if x.year.is_some() && x.year == y.year && !x.title.eq_ignore_ascii_case(&y.title) {
            return Rating(0, "Check title or localized name".into());
        }
    }
    let lang = crate::language::file_code(std::path::Path::new(reference)).unwrap_or_default();
    let refkey = crate::pairing::signature(reference, lang);
    if let Some((x, y)) = refkey
        .as_ref()
        .zip(crate::pairing::signature(release, &sub.language).as_ref())
    {
        if x != y && x.rsplit_once('-').map(|p| p.1) == y.rsplit_once('-').map(|p| p.1) {
            score += 24;
            notes.push("Same release group".into())
        }
    }
    if refkey.is_some()
        && [&sub.release_name, &sub.name]
            .iter()
            .any(|name| crate::pairing::signature(name, &sub.language) == refkey)
    {
        score += 95;
        notes.push("Same release".into());
    }
    if notes.is_empty() {
        return Rating(0, "No shared release information".into());
    }
    Rating(if score <= 0 { -1 } else { score }, notes.join(" · "))
}
#[test]
fn compare_sources_and_episode_conflicts() {
    let v = "Sample.2024.1080p.BluRay.x264-Team";
    let mut s = Subtitle {
        media: Media::Movie,
        release_name: v.into(),
        ..Default::default()
    };
    assert_eq!(rate(v, None, &s).label(), "Excellent");
    s.release_name = "Sample.2024.1080p.WEB-DL.x264-Team".into();
    assert_ne!(rate(v, None, &s).label(), "Excellent");
    s.season = Some(1);
    s.episode = Some(3);
    s.media = Media::Series;
    assert_eq!(rate("Sample.S01E02", Some((1, 2)), &s).label(), "Poor");
    assert!(tags("HDR.DDP5.1.Atmos").contains(&"DDP 5.1"));
}
