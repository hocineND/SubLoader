//! Explicit, read-only release checks. No embedded credentials or automatic downloads.
use serde::Deserialize;
use std::{io::Read,time::Duration,sync::mpsc::{self,Receiver}};
const REPOSITORY:&str="https://github.com/hocineND/SubHunter-RS/releases";
#[derive(Deserialize)]
struct Release {tag_name:String, prerelease:bool, draft:bool}
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum Outcome{Current,Available(String),NoCompatibleRelease}
fn version(tag:&str)->Option<(u64,u64,u64)>{
    let tag=tag.strip_prefix('v').unwrap_or(tag);
    let mut parts=tag.split('.');
    let result=(parts.next()?.parse().ok()?,parts.next()?.parse().ok()?,parts.next()?.parse().ok()?);
    if parts.next().is_some(){return None;}
    Some(result)
}
fn select(releases:&[Release],installed:&str,include_pre:bool)->Result<Outcome,String>{
    let current=version(installed).ok_or("Unsupported installed version")?;
    let best=releases.iter().filter(|r|!r.draft&&(include_pre||!r.prerelease))
        .filter_map(|r|version(&r.tag_name).map(|v|(v,&r.tag_name))).max_by_key(|(v,_)|*v);
    Ok(match best{
        Some((v,t)) if v>current=>Outcome::Available(t.clone()),
        Some(_)=>Outcome::Current,
        None=>Outcome::NoCompatibleRelease,
    })
}
fn check(token:&str,include_pre:bool)->Result<Outcome,String>{
    let client=reqwest::blocking::Client::builder().user_agent(concat!("SubLoader/",env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_|"Cannot create update client")?;
    let mut request=client.get("https://api.github.com/repos/hocineND/SubHunter-RS/releases?per_page=100")
        .header("Accept","application/vnd.github+json").header("X-GitHub-Api-Version","2022-11-28");
    if !token.trim().is_empty(){request=request.bearer_auth(token.trim());}
    let response=request.send().map_err(|_|"GitHub update request failed")?;
    match response.status().as_u16(){
        200=>{},
        401|404=>return Err("Repository is private or inaccessible. Supply an authorized GitHub read token.".into()),
        403|429=>return Err("GitHub denied the request or rate limit was reached.".into()),
        n=>return Err(format!("GitHub HTTP {n}")),
    }
    let mut body=Vec::new();
    response.take(4*1024*1024+1).read_to_end(&mut body).map_err(|_|"Cannot read release metadata")?;
    if body.len()>4*1024*1024{return Err("Release metadata too large".into());}
    let releases:Vec<Release>=serde_json::from_slice(&body).map_err(|_|"Invalid GitHub release metadata")?;
    select(&releases,env!("CARGO_PKG_VERSION"),include_pre)
}
pub(crate) fn start(token:String,include_pre:bool,wake:impl FnOnce()+Send+'static)->Receiver<Result<Outcome,String>>{
    let (tx,rx)=mpsc::channel();
    std::thread::spawn(move||{let _=tx.send(check(&token,include_pre));wake();});
    rx
}
pub(crate) fn show(app:&mut crate::app::App,ui:&mut eframe::egui::Ui){
    ui.separator();ui.heading("Updates");
    ui.label("Checks GitHub only when requested. Nothing is downloaded or installed automatically.");
    crate::theme::setting_row(ui,"Include prereleases","Include development releases in manual update checks.",|ui|{crate::theme::toggle(ui,&mut app.prefs.include_prereleases);});
    ui.label("GitHub read token (optional; session only, never saved)");
    ui.add(eframe::egui::TextEdit::singleline(&mut app.update_token).password(true).hint_text("Fine-grained token: repository Contents read").desired_width(f32::INFINITY));
    ui.horizontal_wrapped(|ui|{
        if ui.add_enabled(app.update_pending.is_none(),eframe::egui::Button::new("Check for updates")).clicked(){
            let ctx=ui.ctx().clone();app.update_pending=Some(start(app.update_token.clone(),app.prefs.include_prereleases,move||ctx.request_repaint()));
            app.update_status="Checking GitHub…".into();
        }
        if ui.button("Clear token").clicked(){app.update_token.clear();}
        ui.hyperlink_to("View releases",REPOSITORY);
    });
    if app.update_pending.is_some(){ui.spinner();}
    if !app.update_status.is_empty(){ui.label(&app.update_status);}
}
#[cfg(test)]mod tests{
    use super::*;
    fn release(tag:&str,pre:bool,draft:bool)->Release{Release{tag_name:tag.into(),prerelease:pre,draft}}
    #[test]fn numeric_order_and_channels(){
        let r=[release("v0.7.9",false,false),release("v0.7.10",true,false),release("v9.0.0",false,true)];
        assert_eq!(select(&r,"0.7.8",false).unwrap(),Outcome::Available("v0.7.9".into()));
        assert_eq!(select(&r,"0.7.9",true).unwrap(),Outcome::Available("v0.7.10".into()));
        assert_eq!(select(&r,"0.7.10",true).unwrap(),Outcome::Current);
    }
    #[test]fn unsupported_tags_are_skipped(){assert_eq!(select(&[release("nightly",false,false)],"0.7.1",false).unwrap(),Outcome::NoCompatibleRelease);}
}
