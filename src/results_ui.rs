//! Cached, adaptive result list with a virtualized flattened hierarchy.
use crate::{model::Subtitle,result_tree::{self,Group},theme::language_name};
use eframe::egui;
use std::collections::{BTreeMap,HashMap};
#[derive(Clone,Debug,PartialEq,Eq,Hash)]
enum Node{Movies,Season(u32),Episode(u32,Group),Unknown}
#[derive(Clone)]
enum Row{Header(Node,String,usize),Subtitle(usize,usize)}
struct Entry{key:String,classification:Option<(u32,Group)>}
#[derive(Default)]
pub(crate) struct ResultsView{
    entries:Vec<Entry>,rows:Vec<Row>,expanded:HashMap<Node,bool>,
    filter:String,language:String,grouped:bool,dirty:bool,visible:usize,
}
fn name(sub:&Subtitle)->&str{if sub.release_name.is_empty(){&sub.name}else{&sub.release_name}}
fn provider(sub:&Subtitle)->&'static str{if sub.offline_id.is_some(){"Offline"}else if sub.os_id.is_some(){"OpenSubtitles"}else{"SubDL"}}
impl ResultsView{
    pub(crate) fn reset(&mut self,subs:&[Subtitle]){
        *self=Self::default();
        self.entries=subs.iter().map(|s|Entry{key:format!("{} {} {} {}",name(s),s.name,provider(s),language_name(&s.language)).to_lowercase(),classification:result_tree::classify(s)}).collect();
        self.dirty=true;
    }
    fn open(&self,node:&Node,default:bool)->bool{self.expanded.get(node).copied().unwrap_or(default)}
    fn rebuild(&mut self,subs:&[Subtitle],filter:&str,language:&str,grouped:bool,season:&str,episode:&str){
        let matching:Vec<usize>=self.entries.iter().enumerate().filter(|(i,e)|(language.is_empty()||subs[*i].language==language)&&(filter.is_empty()||e.key.contains(filter))).map(|(i,_)|i).collect();
        self.visible=matching.len();
        self.rows.clear();
        let mut seasons:BTreeMap<u32,BTreeMap<Group,Vec<usize>>>=BTreeMap::new();
        let mut movies=Vec::new();
        let mut unknown=Vec::new();
        if grouped{
            for &i in &matching{if let Some((s,g))=&self.entries[i].classification{seasons.entry(*s).or_default().entry(g.clone()).or_default().push(i);}else if subs[i].media==crate::model::Media::Movie {movies.push(i);}else{unknown.push(i);}}
        }
        if seasons.is_empty() && (movies.is_empty() || unknown.is_empty()){self.rows.extend(matching.into_iter().map(|i|Row::Subtitle(i,0)));return;}
        if !movies.is_empty() {
            self.rows.push(Row::Header(Node::Movies,format!("Movies · {}",movies.len()),0));
            if self.open(&Node::Movies,true) {
                self.rows.extend(movies.into_iter().map(|i|Row::Subtitle(i,1)));
            }
        }
        let one=seasons.len()==1;
        let filtering=!filter.is_empty()||!language.is_empty();
        for (s,groups) in seasons{
            let node=Node::Season(s);
            let count:usize=groups.values().map(Vec::len).sum();
            let open=self.open(&node,one||season.parse::<u32>().ok()==Some(s)||filtering);
            self.rows.push(Row::Header(node,if s==0 {format!("Specials · {count} subtitles")} else {format!("Season {s:02} · {count} subtitles")},0));
            if !open{continue;}
            let single=groups.len()==1;
            for (g,indices) in groups{
                let node=Node::Episode(s,g.clone());
                let open=self.open(&node,single||filtering||matches!(&g,Group::Episode(e) if episode.parse::<u32>().ok()==Some(*e)));
                self.rows.push(Row::Header(node,format!("{} · {}",g.label(),indices.len()),1));
                if open{self.rows.extend(indices.into_iter().map(|i|Row::Subtitle(i,2)));}
            }
        }
        if !unknown.is_empty(){
            let node=Node::Unknown;
            let open=self.open(&node,true);
            self.rows.push(Row::Header(node,format!("Other results · {}",unknown.len()),0));
            if open{self.rows.extend(unknown.into_iter().map(|i|Row::Subtitle(i,1)));}
        }
    }
    pub(crate) fn show(&mut self,ui:&mut egui::Ui,subs:&[Subtitle],filter:&str,language:&str,grouped:bool,compact:bool,season:&str,episode:&str,download_ready:impl Fn(&Subtitle)->bool)->Option<usize>{
        if self.entries.len()!=subs.len(){self.reset(subs);}
        let normalized=filter.trim().to_lowercase();
        if self.dirty||self.filter!=normalized||self.language!=language||self.grouped!=grouped{
            self.rebuild(subs,&normalized,language,grouped,season,episode);
            self.filter=normalized;self.language=language.to_owned();self.grouped=grouped;self.dirty=false;
        }
        ui.label(format!("{} of {} subtitles",self.visible,subs.len()));
        if self.visible==0{ui.label("No subtitles match these filters.");return None;}
        let row_height=if crate::theme::height(ui)>=44.0{56.0}else if compact{40.0}else{48.0};
        let mut toggle=None;
        let mut selected=None;
        egui::ScrollArea::vertical().id_salt("unified_results").auto_shrink([false,false]).show_rows(ui,row_height,self.rows.len(),|ui,range|{
            for row_index in range{
                ui.push_id(row_index,|ui|{
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(),row_height),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                        match &self.rows[row_index]{
                            Row::Header(node,label,depth)=>{
                                ui.add_space(*depth as f32*12.0);
                                let open=self.rows.get(row_index+1).is_some_and(|r|match r{Row::Header(_,_,d)|Row::Subtitle(_,d)=>d>depth});
                                let response=crate::icons::disclosure(ui,open,label);
                                if response.clicked(){toggle=Some((node.clone(),!open));}
                            }
                            Row::Subtitle(i,depth)=>{
                                let sub=&subs[*i];
                                ui.add_space(*depth as f32*12.0);
                                let wide=ui.available_width()>=520.0;
                                let action_width=if wide{96.0}else{crate::theme::height(ui).max(38.)};
                                let text_width=(ui.available_width()-action_width-2.*ui.spacing().item_spacing.x).max(24.0);
                                let media = match sub.media { crate::model::Media::Movie=>"Movie",crate::model::Media::Series=>"TV",_=>"Local" };
                                let mut meta=format!("{media} · {} · {}",if sub.language.is_empty(){"Unknown language"}else{language_name(&sub.language)},provider(sub));
                                if let Some((s,e))=result_tree::conflict(sub) {
                                    meta.push_str(&format!(" · Check episode: filename says S{s:02}E{e:02}"));
                                }
                                let hint=format!("{}\n{}\n{}",name(sub),meta,sub.name);
                                ui.allocate_ui_with_layout(egui::vec2(text_width,row_height),egui::Layout::top_down(egui::Align::Min),|ui|{
                                    ui.set_width(text_width);
                                    ui.spacing_mut().item_spacing.y=0.0;
                                    ui.add(egui::Label::new(name(sub)).truncate().selectable(true)).on_hover_text(&hint);
                                    ui.add(egui::Label::new(egui::RichText::new(&meta).size(12.0).weak()).truncate()).on_hover_text(&hint);
                                });
                                let ready=download_ready(sub);
                                let description=format!("Download {} · {}",name(sub),meta);
                                let response=crate::icons::action(ui,crate::icons::Icon::ArrowDownload,
                                    if wide{Some("Save")}else{None},&description,action_width,ready);
                                if response.clicked(){selected=Some(*i);}
                            }
                        }
                    });
                });
            }
        });
        if let Some((node,open))=toggle{self.expanded.insert(node,open);self.dirty=true;ui.ctx().request_repaint();}
        selected
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn sub(name:&str,language:&str)->Subtitle{serde_json::from_value(serde_json::json!({"release_name":name,"language":language})).unwrap()}
    #[test]
    fn mixed_results_keep_movies_above_seasons() {
        let mut movie=sub("Film","DE");
        movie.media=crate::model::Media::Movie;
        let subs=vec![sub("Show.S01E02","DE"),movie];
        let mut view=ResultsView::default();
        view.reset(&subs);
        view.rebuild(&subs,"","",true,"","");
        assert!(matches!(view.rows.first(),Some(Row::Header(Node::Movies,_,0))));
        assert!(matches!(view.rows.get(1),Some(Row::Subtitle(1,1))));
        assert!(matches!(view.rows.get(2),Some(Row::Header(Node::Season(1),_,0))));
    }

    #[test]fn groups_and_filters_keep_unknown(){
        let subs=vec![sub("Show.S01E02","DE"),sub("Show.S01E03","EN"),sub("Other","DE")];
        let mut v=ResultsView::default();v.reset(&subs);v.rebuild(&subs,"","DE",true,"1","2");
        assert_eq!(v.visible,2);assert!(v.rows.iter().any(|r|matches!(r,Row::Subtitle(0,_))));assert!(v.rows.iter().any(|r|matches!(r,Row::Subtitle(2,_))));
    }
    #[test]fn flat_list_and_case_insensitive_cache(){
        let subs=vec![sub("Movie.BluRay","DE"),sub("Movie.WEB","EN")];let mut v=ResultsView::default();v.reset(&subs);v.rebuild(&subs,"bluray","",false,"","");
        assert_eq!(v.visible,1);assert!(matches!(v.rows.as_slice(),[Row::Subtitle(0,0)]));
    }
}
