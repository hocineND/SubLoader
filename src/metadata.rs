//! Shared subtitle properties. A release clue is never a measured video property.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Evidence {
    Content,
    Filename,
    Archive,
    Provider,
    User,
}
impl Evidence {
    fn label(self) -> &'static str {
        match self {
            Self::Content => "Subtitle analysis",
            Self::Filename => "Filename guess",
            Self::Archive => "ZIP / NFO",
            Self::Provider => "Download metadata",
            Self::User => "Your correction",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub value: String,
    pub source: Evidence,
}
#[derive(Clone, Debug, Default)]
pub struct Properties {
    pub path: PathBuf,
    fields: BTreeMap<String, Vec<Fact>>,
    pub overrides: BTreeMap<String, String>,
}
pub const EDITABLE: &[&str] = &[
    "Title",
    "Year",
    "Type",
    "Season",
    "Episode",
    "IMDb ID",
    "TMDb ID",
    "Language",
    "Release",
    "FPS",
    "Duration",
    "Video source",
    "Edition",
    "Resolution",
    "Video codec",
    "HDR",
    "Audio",
    "Audio language",
    "Release group",
    "SDH",
    "Forced",
];

impl Properties {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.into(),
            ..Default::default()
        }
    }
    pub fn add(&mut self, field: &str, value: impl AsRef<str>, source: Evidence) {
        let v = value.as_ref().trim();
        if v.is_empty() || v.len() > 4096 || v.chars().any(char::is_control) {
            return;
        }
        let rows = self.fields.entry(field.to_owned()).or_default();
        let fact = Fact {
            value: v.to_owned(),
            source,
        };
        if !rows.contains(&fact) {
            rows.push(fact);
            rows.sort_by(|a, b| b.source.cmp(&a.source));
        }
    }
    pub fn get(&self, field: &str) -> Option<&str> {
        self.fields.get(field)?.first().map(|f| f.value.as_str())
    }
    pub fn origin(&self, field: &str) -> Option<Evidence> {
        self.fields.get(field)?.first().map(|f| f.source)
    }
    pub fn contested(&self, field: &str) -> bool {
        self.fields.get(field).is_some_and(|facts| {
            let Some(first) = facts.first() else {
                return false;
            };
            if first.source == Evidence::User {
                return false;
            }
            facts.iter().any(|f| {
                if field == "FPS" {
                    if let Some((a, b)) = first
                        .value
                        .parse::<f64>()
                        .ok()
                        .zip(f.value.parse::<f64>().ok())
                    {
                        return (a - b).abs() > 0.015;
                    }
                }
                !first.value.eq_ignore_ascii_case(&f.value)
            })
        })
    }
    pub fn fps(&self) -> Option<f64> {
        if self.contested("FPS") {
            return None;
        }
        let v = self.get("FPS")?.parse::<f64>().ok()?;
        (v.is_finite() && (10. ..=120.).contains(&v)).then_some(v)
    }
    pub fn infer_name(&mut self, name: &str, source: Evidence) {
        let p = Path::new(name);
        let stem = if p.extension().is_some_and(|e| {
            ["srt", "ass", "ssa", "vtt", "sub", "zip", "mkv", "mp4"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        }) {
            p.file_stem().and_then(|s| s.to_str()).unwrap_or(name)
        } else {
            name
        };
        let stem = stem.trim_start_matches("sub-");
        if let Ok(v) = crate::video::parse(stem) {
            // A bare obfuscated pack name is not an identified movie.
            if v.year.is_some() || v.episode.is_some() {
                self.add("Title", v.title, source);
                self.add(
                    "Type",
                    if v.episode.is_some() {
                        "TV series"
                    } else {
                        "Movie"
                    },
                    source,
                );
            }
            if let Some(y) = v.year {
                self.add("Year", y.to_string(), source);
            }
            if let Some(s) = v.season {
                self.add("Season", s.to_string(), source);
            }
            if let Some(e) = v.episode {
                self.add("Episode", e.to_string(), source);
            }
        }
        let tags = crate::compatibility::tags(stem);
        for (field, group) in [
            (
                "Video source",
                &["WEB-DL", "WEBRip", "BluRay", "HDTV", "DVD"][..],
            ),
            (
                "Platform",
                &["Netflix", "HBO Max", "Amazon", "Disney+", "Apple TV"][..],
            ),
            (
                "Edition",
                &["Extended", "Theatrical", "Director's cut", "Unrated"][..],
            ),
            ("Resolution", &["2160p", "1080p", "720p"][..]),
            ("Video codec", &["H.264", "HEVC", "AV1"][..]),
            ("HDR", &["HDR", "Dolby Vision"][..]),
            ("Audio", &["DDP 5.1", "DD 5.1", "Atmos", "DTS", "AAC"][..]),
        ] {
            let selected = tags
                .iter()
                .filter(|t| group.contains(t))
                .copied()
                .collect::<Vec<_>>();
            if !selected.is_empty() {
                self.add(field, selected.join(" · "), source);
            }
        }
        if tags.contains(&"SDH") {
            self.add("SDH", "Yes", source);
        }
        if tags.contains(&"Forced") {
            self.add("Forced", "Yes", source);
        }
        if let Some(lang) = super::inventory::member_language(name) {
            self.add("Language", lang, source);
        }
        // Only explicit FPS markers. A BluRay or WEB-DL is not evidence of a particular frame rate.
        let low = stem.to_ascii_lowercase();
        for token in [
            "23.976", "23.98", "24", "25", "29.97", "30", "50", "59.94", "60",
        ] {
            let Some(at) = low
                .find(&format!("{token}fps"))
                .or_else(|| low.find(&format!("{token} fps")))
            else {
                continue;
            };
            if at == 0 || !low.as_bytes()[at - 1].is_ascii_digit() {
                self.add("FPS", token, source);
            }
        }
        if let Some((_, tail)) = stem.rsplit_once('-') {
            let group = tail.split(['.', ' ', '[', '(']).next().unwrap_or_default();
            if !tags.is_empty()
                && group.len() >= 2
                && group.len() <= 32
                && group.chars().all(|c| c.is_ascii_alphanumeric())
                && crate::language::code(group).is_none()
                && crate::compatibility::tags(group).is_empty()
                && !group.bytes().all(|b| b.is_ascii_digit())
            {
                self.add("Release group", group, source);
            }
        }
        for word in stem.split(|c: char| !c.is_ascii_alphanumeric()) {
            if word
                .strip_prefix("tt")
                .is_some_and(|n| n.len() >= 6 && n.bytes().all(|b| b.is_ascii_digit()))
            {
                self.add("IMDb ID", word, source);
            }
        }
    }
    pub fn pairs(&mut self, lines: &str, source: Evidence) {
        for line in lines.lines() {
            if let Some((k, v)) = line.split_once(" · ") {
                let key = match k.to_ascii_lowercase().as_str() {
                    "language" | "subtitle language" => "Language",
                    "imdb" | "imdb id" => "IMDb ID",
                    "tmdb id" => "TMDb ID",
                    "fps" => "FPS",
                    "duration" => "Duration",
                    "sdh" => "SDH",
                    "forced" => "Forced",
                    "movie" | "title" => "Title",
                    "year" => "Year",
                    "audio language" => "Audio language",
                    "episode title" => "Episode title",
                    _ => k,
                };
                let val = if key == "Language" {
                    crate::language::code(v).unwrap_or(v)
                } else {
                    v
                };
                self.add(key, val, source);
            }
        }
    }
    pub fn apply_overrides(&mut self, overrides: &BTreeMap<String, String>) {
        self.overrides = overrides.clone();
        for (k, v) in overrides {
            self.add(k, v, Evidence::User);
        }
    }
    pub fn source_clock_only(&mut self) {
        if let Some(rows) = self.fields.remove("FPS") {
            self.fields.insert("Source release FPS".into(), rows);
        }
    }
    pub fn technical(&self) -> String {
        [
            "Video source",
            "Resolution",
            "Video codec",
            "HDR",
            "Audio",
            "Edition",
            "FPS",
        ]
        .iter()
        .filter_map(|k| {
            self.get(k).map(|v| {
                if *k == "FPS" {
                    format!("{v} fps")
                } else {
                    v.into()
                }
            })
        })
        .collect::<Vec<_>>()
        .join(" · ")
    }
    pub fn warnings(&self, other: &Self) -> Vec<String> {
        let mut out = vec![];
        for k in [
            "IMDb ID",
            "TMDb ID",
            "Season",
            "Episode",
            "Year",
            "Edition",
            "Video source",
            "Platform",
        ] {
            if let Some((a, b)) = self.get(k).zip(other.get(k)) {
                if !a.eq_ignore_ascii_case(b) {
                    out.push(format!("{k}: {a} vs {b}"));
                }
            }
        }
        if let Some((a, b)) = self.fps().zip(other.fps()) {
            if (a - b).abs() > 0.015 {
                out.push(format!("FPS: {a} vs {b} · candidate ×{:.7}", a / b));
            }
        }
        out
    }
    pub fn ratio(&self, reference: &Self) -> Option<f64> {
        // Source clock = frames/source fps; reference clock = frames/reference fps.
        let r = self.fps()? / reference.fps()?;
        ((0.85..=1.18).contains(&r) && (r - 1.).abs() > 0.001).then_some(r)
    }
    pub fn show(&self, ui: &mut eframe::egui::Ui) {
        ui.add(
            eframe::egui::Label::new(self.path.file_name().unwrap_or_default().to_string_lossy())
                .wrap(),
        );
        eframe::egui::Grid::new(("properties", &self.path))
            .num_columns(2)
            .spacing([12., 6.])
            .show(ui, |ui| {
                let keys = EDITABLE
                    .iter()
                    .filter_map(|k| self.fields.get_key_value(*k))
                    .chain(
                        self.fields
                            .iter()
                            .filter(|(k, _)| !EDITABLE.contains(&k.as_str())),
                    );
                for (key, facts) in keys {
                    let f = &facts[0];
                    ui.strong(key);
                    ui.vertical(|ui| {
                        ui.add(eframe::egui::Label::new(&f.value).wrap().selectable(true));
                        ui.weak(f.source.label());
                        if self.contested(key) {
                            ui.colored_label(ui.visuals().warn_fg_color, "Conflicting evidence");
                        }
                        for other in facts
                            .iter()
                            .skip(1)
                            .filter(|x| !x.value.eq_ignore_ascii_case(&f.value))
                        {
                            ui.small(format!("{} · {}", other.value, other.source.label()));
                        }
                    });
                    ui.end_row();
                }
            });
        if self.get("FPS").is_none() {
            ui.weak("FPS: unknown");
        }
    }
    pub fn correction_form(&mut self, ui: &mut eframe::egui::Ui) -> bool {
        let mut changed = false;
        if self.path.is_file() && ui.button("Redetect file encoding").on_hover_text("Forget a manually saved encoding for this file. Reopen or preview it to change the decoded dialogue.").clicked() {
            match crate::inventory::forget_encoding(&self.path) {
                Ok(()) => { *self=crate::inventory::properties(&self.path); changed=true; }
                Err(e) => { ui.label(e); }
            }
        }
        ui.collapsing("Correct metadata", |ui| {
            let error_id = ui.id().with(("metadata-error",&self.path));
            let mut draft = ui.data_mut(|d| d.get_temp::<BTreeMap<String,String>>(ui.id().with(&self.path))).unwrap_or_else(|| self.overrides.clone());
            ui.weak("Empty fields use detected metadata. Corrections are local and do not rewrite the subtitle.");
            for &k in EDITABLE {
                ui.label(k);
                let entry = draft.entry(k.to_owned()).or_default();
                ui.add(eframe::egui::TextEdit::singleline(entry).hint_text(self.get(k).unwrap_or("Unknown")));
            }
            if ui.button("Save corrections").clicked() {
                draft.retain(|_,v| !v.trim().is_empty());
                match crate::inventory::correct(&self.path, draft.clone()) {
                    Ok(()) => {
                        ui.data_mut(|d| d.remove::<String>(error_id));
                        *self = crate::inventory::properties(&self.path);
                        changed = true;
                    }
                    Err(e) => { ui.data_mut(|d| d.insert_temp(error_id,e)); }
                }
            }
            if let Some(e) = ui.data_mut(|d| d.get_temp::<String>(error_id)) { ui.colored_label(ui.visuals().error_fg_color,e); }
            ui.data_mut(|d| d.insert_temp(ui.id().with(&self.path), draft));
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_inference_and_explicit_fps() {
        let mut p = Properties::new(Path::new("x.srt"));
        p.infer_name(
            "Dune.2021.2160p.UHD.BluRay.x265.10bit.HDR.DDP5.1.Atmos-RARBG.de.SDH.srt",
            Evidence::Filename,
        );
        assert_eq!(p.get("Title"), Some("Dune"));
        assert_eq!(p.get("Year"), Some("2021"));
        assert_eq!(p.get("Language"), Some("DE"));
        assert_eq!(p.get("Video source"), Some("BluRay"));
        assert_eq!(p.get("Audio"), Some("DDP 5.1 · Atmos"));
        assert_eq!(p.get("Release group"), Some("RARBG"));
        assert_eq!(p.fps(), None);
        p.infer_name("Dune.2021.25fps.srt", Evidence::Filename);
        assert_eq!(p.fps(), Some(25.));
        p.add("FPS", "23.976", Evidence::Provider);
        assert!(p.contested("FPS"));
        assert_eq!(p.fps(), None);
        p.apply_overrides(&BTreeMap::from([("FPS".into(), "25".into())]));
        assert_eq!(p.fps(), Some(25.));
    }
    #[test]
    fn ratio_direction_and_conflict() {
        let mut a = Properties::default();
        let mut b = a.clone();
        a.add("FPS", "25", Evidence::Provider);
        b.add("FPS", "23.976", Evidence::Archive);
        assert!((a.ratio(&b).unwrap() - 25. / 23.976).abs() < 1e-10);
        a.add("Edition", "Extended", Evidence::Provider);
        b.add("Edition", "Theatrical", Evidence::Filename);
        assert_eq!(a.warnings(&b).len(), 2);
    }
}
