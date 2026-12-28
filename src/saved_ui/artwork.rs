//! Artwork for a previously selected title only. Never run a catalog search
//! while scanning directories. Revalidate each persisted URL before fetching.
use crate::{collection::Title, model::Media, posters};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::mpsc,
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Identity {
    pub name: String,
    pub year: Option<u32>,
    pub series: bool,
    pub imdb: String,
    pub(super) poster: Option<String>,
    pub(super) backdrop: Option<String>,
    pub episode: Option<(u32, u32)>,
}
impl Identity {
    pub fn from_catalog(title: &posters::Title) -> Self {
        Self {
            name: title.name.clone(),
            year: title.year.parse().ok(),
            series: title.media == Media::Series,
            imdb: title.imdb.clone(),
            poster: title.poster.as_ref().map(ToString::to_string),
            backdrop: title.backdrop.as_ref().map(ToString::to_string),
            episode: None,
        }
    }
    pub fn media(&self) -> Media {
        if self.series {
            Media::Series
        } else {
            Media::Movie
        }
    }
    pub fn key(&self) -> String {
        Title::key_for(&self.name, self.year, self.media())
    }
    pub fn catalog(&self) -> Option<posters::Title> {
        posters::parse(
            &serde_json::json!({
                "name":self.name, "id":self.imdb, "year": self.year,
                "poster": self.poster, "background":self.backdrop
            }),
            self.media(),
        )
    }
}

// Bounded session cache. Viewport visibility determines what to request.
// Failures count toward the bound so an unavailable image is not polled every frame.
type ImageKey = (String, bool);
#[derive(Default)]
pub(crate) struct Artwork {
    online: bool,
    links: HashMap<String, [Option<String>; 2]>,
    textures: VecDeque<(ImageKey, Option<egui::TextureHandle>)>,
    pending: Vec<(ImageKey, mpsc::Receiver<Option<egui::ColorImage>>)>,
}
impl Artwork {
    pub(super) fn configure(&mut self, matches: &BTreeMap<String, Identity>, enabled: bool) {
        self.links.clear();
        if self.online != enabled {
            self.pending.clear();
            self.textures.retain(|(_, image)| image.is_some());
        }
        self.online = enabled;
        for item in matches.values() {
            if let Some(title) = item.catalog() {
                self.links.insert(
                    item.key(),
                    [title.poster.map(Into::into), title.backdrop.map(Into::into)],
                );
            }
        }
    }
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        self.pending.retain(|(key, rx)| {
            let pixels = match rx.try_recv() {
                Ok(image) => image,
                Err(mpsc::TryRecvError::Disconnected) => None,
                Err(mpsc::TryRecvError::Empty) => return true,
            };
            let texture = pixels
                .map(|img| ctx.load_texture("saved artwork", img, egui::TextureOptions::LINEAR));
            self.textures.push_front((key.clone(), texture));
            self.textures.truncate(64);
            false
        });
    }
    fn image(&mut self, ui: &egui::Ui, title: &Title, wide: bool) -> Option<egui::TextureHandle> {
        let url = self.links.get(&title.key())?[usize::from(wide)].as_ref()?;
        let key = (url.clone(), wide);
        if let Some(i) = self.textures.iter().position(|(id, _)| id == &key) {
            let hit = self.textures.remove(i)?;
            let handle = hit.1.clone();
            self.textures.push_front(hit);
            return handle;
        }
        if self.pending.len() < 3 && !self.pending.iter().any(|(id, _)| id == &key) {
            let url = reqwest::Url::parse(url).ok()?;
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            let online = self.online;
            std::thread::spawn(move || {
                let _ = tx.send(posters::picture_mode(url, wide, online));
                ctx.request_repaint();
            });
            self.pending.push((key, rx));
        }
        None
    }
    pub(crate) fn poster(&mut self, ui: &egui::Ui, title: &Title) -> Option<egui::TextureHandle> {
        self.image(ui, title, false)
    }
    pub(crate) fn backdrop(&mut self, ui: &egui::Ui, title: &Title) -> Option<egui::TextureHandle> {
        self.image(ui, title, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stored_matches_do_not_grant_arbitrary_network_access() {
        let mut item = Identity {
            name: "Example".into(),
            imdb: "tt1234567".into(),
            year: Some(2022),
            poster: Some("https://example.org/poster".into()),
            backdrop: Some("file:///example".into()),
            ..Default::default()
        };
        let title = item.catalog().unwrap();
        assert_eq!(title.year, "2022");
        assert!(title.poster.is_none() && title.backdrop.is_none());
        item.imdb = "invalid".into();
        assert!(item.catalog().is_none());
    }
    #[test]
    fn offline_artwork_keeps_validated_links_for_cache_only() {
        let item = Identity {
            name: "Example".into(),
            imdb: "tt1234567".into(),
            poster: Some("https://images.metahub.space/poster/small/tt1234567/img".into()),
            ..Default::default()
        };
        let matches = BTreeMap::from([(item.key(), item)]);
        let mut art = Artwork::default();
        art.configure(&matches, true);
        assert!(art.links.values().next().unwrap()[0].is_some());
        assert!(art.pending.is_empty());
        art.configure(&matches, false);
        assert!(!art.online);
        assert!(!art.links.is_empty());
    }
}
