//! Session-only SRT handoff. No directory scans or saved history.
use eframe::egui;
use std::path::PathBuf;

struct Batch {
    generation: u64,
    language: String,
    files: Vec<PathBuf>,
}

#[derive(Default)]
pub(crate) struct RecentTracks {
    batches: Vec<Batch>,
}

impl RecentTracks {
    pub fn remember(&mut self, generation: u64, language: String, files: Vec<PathBuf>) {
        if files.is_empty() {return;}
        self.batches.insert(0,Batch{generation,language,files});
        self.batches.truncate(6);
    }

    pub fn count(&self) -> usize {
        self.batches.iter().map(|b|b.files.len()).sum()
    }

    pub fn clear(&mut self) {
        self.batches.clear();
    }

    // Only suggest a pair from consecutive single-SRT downloads in the same
    // search and folder. The user still reviews both names before generating.
    pub fn suggestion(&self) -> (Option<PathBuf>,Option<PathBuf>) {
        let Some(latest)=self.batches.first() else { return (None,None); };
        let [second]=latest.files.as_slice() else { return (None,None); };
        if let Some(previous)=self.batches.get(1) {
            if let [first]=previous.files.as_slice() {
                if previous.generation==latest.generation && first!=second
                    && first.parent()==second.parent() && !latest.language.is_empty()
                    && !previous.language.is_empty() && latest.language!=previous.language
                {
                    return (Some(first.clone()),Some(second.clone()));
                }
            }
        }
        (Some(second.clone()),None)
    }

    pub fn picker(&self,ui:&mut egui::Ui,top:bool,path:&mut Option<PathBuf>) -> bool {
        if self.batches.is_empty() {return false;}
        let mut changed=false;
        let width=(ui.available_width()-20.0).clamp(90.0,480.0);
        let recent=egui::ComboBox::from_id_salt(("recent_srt",top))
            .width(width).selected_text("Choose from downloads").show_ui(ui,|ui|{
            for batch in &self.batches {
                let folder=batch.files[0].parent().and_then(|p|p.file_name())
                    .map(|s|s.to_string_lossy().into_owned()).unwrap_or_default();
                ui.strong(format!("{} · {}",crate::theme::language_name(&batch.language),folder));
                for file in &batch.files {
                    let name=file.file_name().unwrap_or_default().to_string_lossy();
                    let row=egui::Button::new(name.as_ref()).selected(path.as_ref()==Some(file)).truncate();
                    if ui.add(row).on_hover_text(file.display().to_string()).clicked() {
                        *path=Some(file.clone());
                        changed=true;
                        ui.close();
                    }
                }
            }
        });
        crate::icons::named(ui,&recent.response,if top {"Choose top track from downloads"}else{"Choose bottom track from downloads"});
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggests_in_download_order_and_skips_archives() {
        let mut recent=RecentTracks::default();
        recent.remember(1,"DE".into(),vec!["Film/a.srt".into()]);
        recent.remember(1,"AR".into(),vec!["Film/b.srt".into()]);
        recent.remember(2,"EN".into(),vec![]);
        assert_eq!(recent.suggestion(),(Some("Film/a.srt".into()),Some("Film/b.srt".into())));
        recent.remember(1,"EN".into(),vec!["Film/c.srt".into(),"Film/d.srt".into()]);
        assert_eq!(recent.suggestion(),(None,None));
        recent.clear();
        assert_eq!(recent.count(),0);
    }
    #[test]
    fn never_suggest_cross_episode_or_cross_search_pairs() {
        for (generation,language,file) in [(1,"AR","E02/b.srt"),(2,"AR","E01/b.srt"),(1,"DE","E01/b.srt")] {
            let mut recent=RecentTracks::default();
            recent.remember(1,"DE".into(),vec!["E01/a.srt".into()]);
            recent.remember(generation,language.into(),vec![file.into()]);
            assert!(recent.suggestion().1.is_none());
        }
    }
}
