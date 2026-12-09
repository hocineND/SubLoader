//! Public release discovery. No credentials, silent installation or background service.
use serde::Deserialize;
use std::{io::Read,time::Duration,sync::mpsc::{self,Receiver}};
const REPOSITORY:&str="https://github.com/hocineND/SubLoader/releases";
const API:&str="https://api.github.com/repos/hocineND/SubLoader/releases?per_page=100";
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,serde::Serialize,Deserialize)]
pub(crate) enum Channel{#[default] Stable,Development}
#[derive(Deserialize)]
struct Release{tag_name:String,prerelease:bool,draft:bool,#[serde(default)] assets:Vec<Asset>}
#[derive(Deserialize)]
struct Asset{name:String,size:u64,#[serde(default)] digest:Option<String>}
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum Outcome{Current,Available(String),NoCompatibleRelease}
fn version(tag:&str)->Option<(u64,u64,u64)>{
    let mut parts=tag.strip_prefix('v').unwrap_or(tag).split('.');
    let result=(parts.next()?.parse().ok()?,parts.next()?.parse().ok()?,parts.next()?.parse().ok()?);
    if parts.next().is_some(){return None;}Some(result)
}
// Immutable development tag: dev-<run id>-<full source SHA>.
fn dev_tag(tag:&str)->Option<(u64,&str)>{
    let (run,sha)=tag.strip_prefix("dev-")?.split_once('-')?;
    if sha.len()!=40||!sha.bytes().all(|b|b.is_ascii_hexdigit()){return None;}
    Some((run.parse().ok()?,sha))
}
fn eligible(r:&Release)->bool{
    // Only the new distribution contract is offered; legacy assets remain manually available.
    ["subloader.exe","SubLoader-Setup-x64.exe"].iter().all(|name|r.assets.iter().any(|a|a.name==*name&&a.size>0&&a.size<=128*1024*1024&&a.digest.as_deref().and_then(|d|d.strip_prefix("sha256:")).is_some_and(|d|d.len()==64&&d.bytes().all(|b|b.is_ascii_hexdigit()))))
}
fn select(releases:&[Release],installed:&str,sha:&str,run:u64,channel:Channel)->Result<Outcome,String>{
    match channel{
        Channel::Stable=>{
            let current=version(installed).ok_or("Unsupported installed version")?;
            let best=releases.iter().filter(|r|!r.draft&&!r.prerelease&&eligible(r)).filter_map(|r|version(&r.tag_name).map(|v|(v,&r.tag_name))).max_by_key(|(v,_)|*v);
            Ok(match best{Some((v,t)) if v>current=>Outcome::Available(t.clone()),Some(_)=>Outcome::Current,None=>Outcome::NoCompatibleRelease})
        }
        Channel::Development=>{
            let best=releases.iter().filter(|r|!r.draft&&r.prerelease&&eligible(r)).filter_map(|r|dev_tag(&r.tag_name).map(|(n,s)|(n,s,&r.tag_name))).max_by_key(|(n,_,_)|*n);
            Ok(match best{Some((n,s,t)) if s!=sha&&n>run=>Outcome::Available(t.clone()),Some(_)=>Outcome::Current,None=>Outcome::NoCompatibleRelease})
        }
    }
}
fn check(channel:Channel)->Result<Outcome,String>{
    let client=reqwest::blocking::Client::builder().user_agent(concat!("SubLoader/",env!("CARGO_PKG_VERSION"))).timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_|"Cannot create update client")?;
    let response=client.get(API).header("Accept","application/vnd.github+json").send().map_err(|_|"GitHub update request failed")?;
    match response.status().as_u16(){200=>{},403|429=>return Err("GitHub rate limit reached. Try again later.".into()),n=>return Err(format!("GitHub HTTP {n}"))}
    let mut body=Vec::new();response.take(4*1024*1024+1).read_to_end(&mut body).map_err(|_|"Cannot read release metadata")?;
    if body.len()>4*1024*1024{return Err("Release metadata too large".into());}
    let releases:Vec<Release>=serde_json::from_slice(&body).map_err(|_|"Invalid GitHub release metadata")?;
    select(&releases,env!("CARGO_PKG_VERSION"),env!("SUBLOADER_BUILD_SHA"),env!("SUBLOADER_BUILD_RUN").parse().unwrap_or(0),channel)
}
pub(crate) fn start(channel:Channel,wake:impl FnOnce()+Send+'static)->Receiver<Result<Outcome,String>>{
    let (tx,rx)=mpsc::channel();std::thread::spawn(move||{let _=tx.send(check(channel));wake();});rx
}
pub(crate) fn show(app:&mut crate::app::App,ui:&mut eframe::egui::Ui){
    ui.separator();ui.heading("Software updates");
    let sha=env!("SUBLOADER_BUILD_SHA");ui.label(format!("Installed: {} · {}",env!("CARGO_PKG_VERSION"),&sha[..sha.len().min(12)]));
    ui.add_enabled_ui(app.update_pending.is_none(),|ui|{
        let old=app.prefs.update_channel;
        ui.radio_value(&mut app.prefs.update_channel,Channel::Stable,"Stable — recommended");
        ui.radio_value(&mut app.prefs.update_channel,Channel::Development,"Development — testing builds");
        if old!=app.prefs.update_channel{app.update_status.clear();}
        if app.prefs.update_channel==Channel::Development{ui.label("Development builds may contain bugs. Only separately reviewed releases are eligible.");}
        if ui.button("Check for updates").clicked(){
            let ctx=ui.ctx().clone();app.update_pending=Some(start(app.prefs.update_channel,move||ctx.request_repaint()));app.update_status="Checking GitHub…".into();
        }
    });
    if app.update_pending.is_some(){ui.spinner();}
    if !app.update_status.is_empty(){ui.label(&app.update_status);}
    ui.hyperlink_to("View releases",REPOSITORY);
    ui.label("Automatic installation is not enabled until the update security and rollback review is complete.");
}
#[cfg(test)]mod tests{
    use super::*;
    fn release(tag:&str,pre:bool)->Release{Release{tag_name:tag.into(),prerelease:pre,draft:false,assets:["subloader.exe","SubLoader-Setup-x64.exe"].iter().map(|n|Asset{name:(*n).into(),size:1,digest:Some(format!("sha256:{}","a".repeat(64)))}).collect()}}
    #[test]fn stable_excludes_dev(){let r=[release("v1.0.1",false),release("v9.0.0",true)];assert_eq!(select(&r,"1.0.0","unknown",0,Channel::Stable).unwrap(),Outcome::Available("v1.0.1".into()));}
    #[test]fn dev_tracks_run_and_sha(){let sha="a".repeat(40);let tag=format!("dev-42-{sha}");let r=[release(&tag,true)];assert_eq!(select(&r,"1.0.0","unknown",41,Channel::Development).unwrap(),Outcome::Available(tag.clone()));assert_eq!(select(&r,"1.0.0",&sha,41,Channel::Development).unwrap(),Outcome::Current);assert_eq!(select(&r,"1.0.0","unknown",43,Channel::Development).unwrap(),Outcome::Current);}
    #[test]fn missing_digest_rejected(){let mut r=release("v1.0.1",false);r.assets[0].digest=None;assert_eq!(select(&[r],"1.0.0","unknown",0,Channel::Stable).unwrap(),Outcome::NoCompatibleRelease);}
}
