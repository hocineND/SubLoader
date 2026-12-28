//! Optional Cinemeta metadata only. Never share subtitle credentials or fetch streams.
use crate::model::Media;
use eframe::egui;
use crate::icons::{self,Icon};
use reqwest::{blocking::Client, Url};
use serde_json::Value;
use std::{io::{Cursor, Read}, sync::mpsc::{self, Receiver}, time::Duration};

#[derive(Clone)]
pub(crate) struct Title {
    pub name: String,
    pub media: Media,
    pub imdb: String,
    pub year: String,
    poster: Option<Url>,
}

fn trusted(url: &Url) -> bool {
    url.scheme() == "https" && url.port_or_known_default() == Some(443)
        && url.username().is_empty() && url.password().is_none()
        && matches!(url.host_str(), Some("images.metahub.space" | "image.tmdb.org"
            | "m.media-amazon.com" | "images.strem.io" | "images.cinemeta.strem.io"))
}

fn parse(row: &Value, media: Media) -> Option<Title> {
    let name = row["name"].as_str()?.trim();
    let imdb = row["id"].as_str()?;
    let digits = imdb.strip_prefix("tt")?;
    if !(7..=12).contains(&digits.len()) || !digits.bytes().all(|c| c.is_ascii_digit())
        || name.is_empty() || name.len() > 350 || name.chars().any(char::is_control) {
        return None;
    }
    let raw = row["releaseInfo"].as_str().or_else(||row["year"].as_str()).map(str::to_owned)
        .unwrap_or_else(|| row["year"].to_string());
    let year = raw.get(..4).filter(|s| s.bytes().all(|c| c.is_ascii_digit())).unwrap_or("");
    let poster = row["poster"].as_str().and_then(|s| Url::parse(s).ok()).filter(trusted);
    Some(Title { name:name.into(), media, imdb:imdb.into(), year:year.into(), poster })
}

fn client() -> Option<Client> {
    Client::builder().user_agent(concat!("SubLoader/",env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() <= 2 && trusted(attempt.url()) {
                attempt.follow()
            } else { attempt.stop() }
        })).build().ok()
}

fn get(client:&Client, url:Url, limit:u64) -> Option<Vec<u8>> {
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() || response.content_length().is_some_and(|n| n>limit) {
        return None;
    }
    let mut bytes=Vec::new();
    response.take(limit+1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn catalog_url(query:&str, media:Media) -> Option<Url> {
    let kind=if media==Media::Movie {"movie"} else {"series"};
    // Stremio extras are form fields in a path segment. Protect &, + and /.
    let mut encoder=Url::parse("https://v3-cinemeta.strem.io/").ok()?;
    encoder.query_pairs_mut().append_pair("search",query);
    let extras=encoder.query()?.replace('+',"%20");
    Url::parse(&format!("https://v3-cinemeta.strem.io/catalog/{kind}/top/{extras}.json")).ok()
}

fn catalog(client:&Client, query:&str, media:Media) -> Option<Vec<Title>> {
    let bytes=get(client,catalog_url(query,media)?,2*1024*1024)?;
    let data:Value=serde_json::from_slice(&bytes).ok()?;
    Some(data["metas"].as_array()?.iter().filter_map(|row| parse(row,media)).take(12).collect())
}

fn picture(url:Url) -> Option<egui::ColorImage> {
    let bytes=get(&client()?,url,4*1024*1024)?;
    let mut reader=image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(3000);
    limits.max_image_height=Some(4500);
    limits.max_alloc=Some(64*1024*1024);
    reader.limits(limits);
    let image=reader.decode().ok()?.thumbnail(192,288).into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize,image.height() as usize], image.as_raw()))
}

fn worker<T: Send+'static>(ctx:&egui::Context, job:impl FnOnce()->T+Send+'static) -> Receiver<T> {
    let (tx,rx)=mpsc::channel();
    let wake=ctx.clone();
    std::thread::spawn(move || {
        let _=tx.send(job());
        wake.request_repaint();
    });
    rx
}

#[derive(Default)]
pub(crate) struct Picker {
    lookup: Option<Receiver<(Vec<Title>,bool)>>,
    image: Option<(usize, Receiver<Option<egui::ColorImage>>)>,
    cards: Vec<(Title,Option<egui::TextureHandle>)>,
    message: String,
    query: String,
    kind: Media,
    list: bool,
    year_filter: String,
    back: bool,
    pub chosen: Option<Title>,
}

impl Picker {
    pub fn select(&mut self, title: Title) {
        self.chosen=Some(title);
    }

    pub fn take_back(&mut self) -> Option<(String,Media)> {
        if !std::mem::take(&mut self.back) {return None;}
        self.chosen=None;
        Some((self.query.clone(),self.kind))
    }

    pub fn browsing(&self) -> bool {
        self.chosen.is_none() && (self.lookup.is_some() || !self.message.is_empty())
    }

    pub fn reset_if_changed(&mut self, text:&str, media:Media, online:bool) {
        let matches = match &self.chosen {
            Some(t) => text.trim()==t.name && media==t.media,
            None => text.trim()==self.query && media==self.kind,
        };
        if !online || !matches {
            *self=Self::default();
        }
    }

    pub fn button(&mut self, ui:&mut egui::Ui, text:&str, media:Media) {
        let query=text.trim();
        let ready=(2..=160).contains(&query.chars().count()) && self.lookup.is_none();
        if ui.add_enabled(ready,icons::button(ui,Icon::Image,if self.browsing() {"Refresh titles"} else {"Find posters"}))
            .on_hover_text("Send this title to Cinemeta. Poster hosts receive image requests.")
            .clicked() {
            *self=Self { query:query.into(), kind:media, ..Default::default() };
            let query=query.to_owned();
            self.lookup=Some(worker(ui.ctx(),move || {
                let Some(http)=client() else { return (Vec::new(),true); };
                let mut cards=Vec::new();
                let mut limited=false;
                for kind in [Media::Movie, Media::Series] {
                    if media!=Media::All && kind!=media {continue;}
                    match catalog(&http,&query,kind) {
                        Some(mut rows)=>cards.append(&mut rows),
                        None=>limited=true,
                    }
                }
                (cards,limited)
            }));
        }
    }

    pub fn show(&mut self, ui:&mut egui::Ui) -> Option<Title> {
        use mpsc::TryRecvError;
        if let Some(rx)=&self.lookup {
            let (rows,limited)=match rx.try_recv() {
                Ok(data)=>data,
                Err(TryRecvError::Disconnected)=>(Vec::new(),true),
                Err(TryRecvError::Empty)=>{
                    ui.horizontal(|ui|{ui.spinner();ui.label("Finding titles on Cinemeta…");});
                    return None;
                }
            };
            self.lookup=None;
            self.cards=rows.into_iter().map(|t|(t,None)).collect();
            self.message=match (self.cards.is_empty(),limited) {
                (true,true)=>"Catalog unavailable. Search by title instead.",
                (true,false)=>"No catalog matches. Try searching by title.",
                (false,true)=>"Some catalog results are unavailable.",
                _=>"Choose a title to narrow your subtitle search.",
            }.into();
        }
        if let Some((i,rx))=&self.image {
            match rx.try_recv() {
                Ok(Some(pixels))=>{
                    self.cards[*i].1=Some(ui.ctx().load_texture("poster",pixels,egui::TextureOptions::LINEAR));
                    self.image=None;
                }
                Err(TryRecvError::Empty)=>(),
                _=>self.image=None,
            }
        }
        if let Some(chosen)=&self.chosen {
            let mut clear=false;
            ui.horizontal_wrapped(|ui|{
                if let Some((_,Some(texture)))=self.cards.iter().find(|(t,_)|t.imdb==chosen.imdb && t.media==chosen.media) {
                    let size=texture.size_vec2();
                    ui.image((texture.id(),size*(58.0/size.y).min(48.0/size.x)));
                }
                ui.strong(&chosen.name);
                ui.weak(format!("{} {} · {}",chosen.media.label(),chosen.year,chosen.imdb));
                if !self.cards.is_empty() && ui.button("Back to titles").clicked() {
                    self.back=true;
                }
                clear=ui.button("Clear selection").clicked();
            });
            if clear {*self=Self::default();}
            return None;
        }
        if self.message.is_empty() {return None;}
        let mut close=false;
        ui.horizontal_wrapped(|ui|{
            ui.hyperlink_to("Cinemeta","https://www.stremio.com/");
            ui.label(&self.message);
            close=ui.button("Close").clicked();
        });
        if close {*self=Self::default();return None;}
        if self.cards.is_empty(){return None;}
        let mut picked=None;
        let mut years:Vec<_>=self.cards.iter().map(|(t,_)|t.year.as_str())
            .filter(|s|!s.is_empty()).collect();
        years.sort_unstable_by(|a,b|b.cmp(a));
        years.dedup();
        ui.horizontal_wrapped(|ui|{
            if icons::choice(ui,Icon::Grid,"Posters",!self.list).clicked(){self.list=false;}
            if icons::choice(ui,Icon::List,"List",self.list).clicked(){self.list=true;}
            if years.len()>1 {
                let current=if self.year_filter.is_empty() {"All years".to_owned()} else {self.year_filter.clone()};
                let years_menu=egui::ComboBox::from_id_salt("poster_year").selected_text(current).width(92.0).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.year_filter,String::new(),"All years");
                    for year in years {ui.selectable_value(&mut self.year_filter,year.to_owned(),year);}
                });
                icons::named(ui,&years_menu.response,"Filter titles by year");
            }
            let count=self.cards.iter().filter(|(t,_)|self.year_filter.is_empty()||t.year==self.year_filter).count();
            ui.weak(format!("{count} of {} titles",self.cards.len()));
        });
        let year=&self.year_filter;
        if self.list {
            egui::ScrollArea::vertical().id_salt(("title_list",&self.query,year))
                .max_height(190.0).show(ui,|ui|{
                for (title,_) in &self.cards {
                    if !year.is_empty() && &title.year!=year {continue;}
                    let kind=if title.media==Media::Movie {"Movie"}else{"TV"};
                    let label=format!("{kind}  ·  {}  ·  {}",if title.year.is_empty(){"Unknown year"}else{title.year.as_str()},title.name);
                    if ui.selectable_label(false,label).on_hover_text(&title.imdb).clicked(){
                        picked=Some(title.clone());
                    }
                }
            });
            return picked;
        }
        let image=&mut self.image;
        let cards=&mut self.cards;
        egui::ScrollArea::horizontal().id_salt(("posters",&self.query,self.kind.label(),year))
            .max_height(202.0).show(ui,|ui|{
            ui.horizontal_top(|ui|{
                for (i,(title,texture)) in cards.iter_mut().enumerate() {
                    if !year.is_empty() && &title.year!=year {continue;}
                    ui.vertical(|ui|{
                        ui.set_width(112.0);
                        let (rect,response)=ui.allocate_exact_size(egui::vec2(112.0,144.0),egui::Sense::click());
                        let label=format!("{} {}",title.name,title.year);
                        response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,ui.is_enabled(),label.as_str()));
                        let fill=ui.visuals().widgets.inactive.bg_fill;
                        ui.painter().rect_filled(rect,6,fill);
                        if let Some(handle)=texture {
                            let size=handle.size_vec2();
                            let scale=(rect.width()/size.x).min(rect.height()/size.y);
                            let dst=egui::Rect::from_center_size(rect.center(),size*scale);
                            ui.painter().image(handle.id(),dst,egui::Rect::from_min_max(egui::pos2(0.,0.),egui::pos2(1.,1.)),egui::Color32::WHITE);
                        } else {
                            ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,&title.imdb,egui::FontId::proportional(12.),ui.visuals().text_color());
                            if ui.is_enabled() && ui.is_rect_visible(rect) && image.is_none() {
                                if let Some(url)=title.poster.take() {
                                    *image=Some((i,worker(ui.ctx(),move ||picture(url))));
                                }
                            }
                        }
                        if response.hovered() || response.has_focus() {
                            ui.painter().rect_stroke(rect,6,egui::Stroke::new(2.,crate::theme::accent(ui.visuals().dark_mode)),egui::StrokeKind::Inside);
                        }
                        if response.on_hover_text(label).clicked() {picked=Some(title.clone());}
                        ui.add(egui::Label::new(egui::RichText::new(&title.name).strong()).truncate()).on_hover_text(&title.name);
                        ui.weak(format!("{}  {}",if title.media==Media::Movie {"Movie"}else{"TV"},title.year));
                    });
                }
            });
        });
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn back_restores_catalog_without_a_second_request() {
        let row=json!({"name":"Example Film","id":"tt1234567","year":2024});
        let title=parse(&row,Media::Movie).unwrap();
        let mut picker=Picker{query:"Example".into(),kind:Media::All,list:true,
            year_filter:"2024".into(),cards:vec![(title.clone(),None)],..Default::default()};
        picker.select(title);
        picker.reset_if_changed("Example Film",Media::Movie,true);
        assert!(picker.chosen.is_some());
        picker.back=true;
        assert_eq!(picker.take_back(),Some(("Example".into(),Media::All)));
        assert!(picker.chosen.is_none() && picker.list && picker.lookup.is_none());
        assert_eq!(picker.cards.len(),1);
        assert_eq!(picker.year_filter,"2024");
        assert!(picker.take_back().is_none());
    }

    #[test]
    fn only_trusted_artwork_hosts() {
        for url in ["http://image.tmdb.org/a","https://images.metahub.space.invalid/a",
                    "https://127.0.0.1/x","https://image.tmdb.org:8000/x"] {
            assert!(!trusted(&Url::parse(url).unwrap()));
        }
        assert!(trusted(&Url::parse("https://images.metahub.space/poster/small/tt1234567/img").unwrap()));
    }

    #[test]
    fn query_is_one_path_segment() {
        let url=catalog_url("A/B #1?",Media::Movie).unwrap();
        assert_eq!(url.path(),"/catalog/movie/top/search=A%2FB%20%231%3F.json");
        assert!(url.query().is_none());
        let encoded=catalog_url("A&B + C",Media::Series).unwrap();
        assert_eq!(encoded.path(),"/catalog/series/top/search=A%26B%20%2B%20C.json");
    }

    #[test]
    fn preserve_title_without_art_and_drop_stale_ids() {
        let mut row=json!({"name":"Example","id":"tt1234567","releaseInfo":"2019–2023"});
        let title=parse(&row,Media::Series).unwrap();
        assert_eq!(title.year,"2019");
        assert!(title.poster.is_none());
        let mut picker=Picker::default();
        picker.select(title.clone());
        picker.reset_if_changed("Example",Media::Series,true);
        assert!(picker.chosen.is_some());
        picker.reset_if_changed("Example",Media::Series,false);
        assert!(picker.chosen.is_none());
        picker.select(title);
        picker.reset_if_changed("Other",Media::Series,true);
        assert!(picker.chosen.is_none());
        row["releaseInfo"]=Value::Null;
        row["year"]=json!("2026");
        assert_eq!(parse(&row,Media::Movie).unwrap().year,"2026");
        row["id"]=json!("tt1234567&extra=1");
        assert!(parse(&row,Media::Movie).is_none());
    }
}
