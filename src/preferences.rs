use serde::{Deserialize,Serialize};
use std::path::PathBuf;
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub library: crate::saved_ui::LibraryPrefs,
    pub local_folder:Option<PathBuf>,
    pub theme:String, pub mica_alt:bool, pub compact:bool, pub touch:bool, pub language:String, pub group_results:bool,
    pub index:Option<PathBuf>, pub blob:Option<PathBuf>, pub destination:Option<PathBuf>,
    pub extract_archives:bool, pub update_channel:crate::updates::Channel,
    pub check_updates_on_startup:bool, pub automatic_updates:bool,
    pub(crate) poster_order: crate::posters::PosterOrder,
    pub poster_search:bool, pub online:bool, pub window_size:[f32;2],
}
impl Default for Preferences {
    fn default()->Self {Self{library:Default::default(),local_folder:None,theme:"System".into(),mica_alt:false,compact:false,touch:false,language:"DE".into(),group_results:true,index:None,blob:None,destination:None,extract_archives:true,update_channel:crate::updates::Channel::Stable,check_updates_on_startup:false,automatic_updates:false,poster_order:Default::default(),poster_search:true,online:false,window_size:[900.0,690.0]}}
}
fn config_path(name:&str)->Result<PathBuf,String>{
    let base=std::env::var_os("APPDATA").or_else(||std::env::var_os("XDG_CONFIG_HOME")).map(PathBuf::from).or_else(||std::env::var_os("HOME").map(|p|PathBuf::from(p).join(".config"))).ok_or("No local configuration directory")?;
    Ok(base.join(name).join("settings.json"))
}
pub(crate) fn path()->Result<PathBuf,String>{config_path("SubLoader")}
pub(crate) fn extension_root()->Result<PathBuf,String>{Ok(path()?.parent().ok_or("Invalid config directory")?.join("extensions"))}
pub fn load()->Preferences{
    let Ok(new)=path() else{return Preferences::default();};
    match std::fs::read(&new){
        Ok(bytes)=>serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{
            if let Some(old)=config_path("SubHunter-RS").ok().and_then(|p|std::fs::read(p).ok()).and_then(|b|serde_json::from_slice::<Preferences>(&b).ok()){
                let _=save(&old);old
            }else{Preferences::default()}
        }
        Err(_)=>Preferences::default()
    }
}
pub fn save(p:&Preferences)->Result<(),String>{
    let path=path()?;std::fs::create_dir_all(path.parent().ok_or("Invalid config path")?).map_err(|e|e.to_string())?;
    let bytes=serde_json::to_vec_pretty(p).map_err(|e|e.to_string())?;
    let temp=path.with_extension("tmp");
    std::fs::write(&temp,bytes).map_err(|e|e.to_string())?;
    std::fs::rename(temp,path).map_err(|e|e.to_string())
}
// Keep the legacy credential service identifier for compatibility with existing installs.
#[cfg(windows)]
pub fn load_key(provider:&str)->String{keyring::Entry::new("SubHunter-RS",provider).and_then(|e|e.get_password()).unwrap_or_default()}
#[cfg(not(windows))]
pub fn load_key(_: &str)->String{String::new()}
#[cfg(windows)]
pub fn save_key(provider:&str,key:&str)->Result<(),String>{
    let e=keyring::Entry::new("SubHunter-RS",provider).map_err(|e|e.to_string())?;
    if key.is_empty(){match e.delete_credential(){Ok(())|Err(keyring::Error::NoEntry)=>Ok(()),Err(e)=>Err(e.to_string())}}
    else{e.set_password(key).map_err(|e|e.to_string())}
}
#[cfg(not(windows))]
pub fn save_key(_: &str,_:&str)->Result<(),String>{Err("Persistent credentials are only supported on Windows".into())}
#[cfg(test)]
mod tests{
    #[test]
    fn startup_checks_require_opt_in_even_for_existing_development_users() {
        let mut prefs: super::Preferences = serde_json::from_str(r#"{"update_channel":"Development"}"#).unwrap();
        assert!(!prefs.check_updates_on_startup);
        assert_eq!(super::Preferences::default().update_channel, crate::updates::Channel::Stable);
        assert!(!prefs.automatic_updates);
        let old: super::Preferences = serde_json::from_str(r#"{"check_updates_on_startup":true}"#).unwrap();
        assert!(old.check_updates_on_startup && !old.automatic_updates);
        prefs.automatic_updates = true;
        let saved = serde_json::to_string(&prefs).unwrap();
        assert_eq!(serde_json::from_str::<super::Preferences>(&saved).unwrap(), prefs);
    }

    #[test]
    fn old_preferences_keep_their_density() {
        let mut p:super::Preferences=serde_json::from_str(r#"{"compact":true}"#).unwrap();
        assert!(p.compact && !p.touch);
        p.touch=true;
        p.compact=false;
        let saved=serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<super::Preferences>(&saved).unwrap(),p);
    }
    #[test]
    fn poster_order_defaults_and_persists() {
        use crate::posters::PosterOrder;
        let mut p: super::Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(p.poster_order, PosterOrder::Catalog);
        p.poster_order = PosterOrder::Newest;
        let saved = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<super::Preferences>(&saved).unwrap().poster_order, PosterOrder::Newest);
    }
    #[test]fn archive_preference_defaults_and_persists(){let mut p:super::Preferences=serde_json::from_str("{}").unwrap();assert!(p.extract_archives);p.extract_archives=false;let s=serde_json::to_string(&p).unwrap();assert!(!serde_json::from_str::<super::Preferences>(&s).unwrap().extract_archives);}
    #[test]fn config_contains_no_secrets(){let p=super::Preferences::default();let s=serde_json::to_string(&p).unwrap();assert!(!s.contains("api_key"));assert_eq!(serde_json::from_str::<super::Preferences>(&s).unwrap(),p);}
}
