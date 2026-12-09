//! Read-only discovery of locally staged extensions. Discovery never executes code.
use crate::extension_protocol::Manifest;
use std::{path::{Path,PathBuf},io::Read};
const MAX_MANIFEST:u64=32*1024;
const MAX_ENTRIES:usize=256;
#[derive(Debug)]
pub(crate) struct Entry{pub manifest:Manifest,pub executable:PathBuf}
#[derive(Default,Debug)]
pub(crate) struct Inventory{pub entries:Vec<Entry>,pub rejected:Vec<String>}
pub(crate) fn root()->Result<PathBuf,String>{crate::preferences::extension_root()}
pub(crate) fn ordinary(path:&Path,dir:bool)->Result<(),String>{
    let meta=std::fs::symlink_metadata(path).map_err(|e|format!("Cannot inspect file: {e}"))?;
    if meta.file_type().is_symlink(){return Err("Symbolic links are not supported".into());}
    #[cfg(windows)]{
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes()&0x400!=0{return Err("Reparse points are not supported".into());}
    }
    if if dir{!meta.is_dir()}else{!meta.is_file()}{return Err("Unexpected file type".into());}
    Ok(())
}
pub(crate) fn inspect(dir:&Path)->Result<Entry,String>{
    ordinary(dir,true)?;
    let path=dir.join("manifest.json");ordinary(&path,false)?;
    let mut bytes=Vec::new();
    std::fs::File::open(&path).map_err(|e|e.to_string())?.take(MAX_MANIFEST+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len() as u64>MAX_MANIFEST{return Err("Manifest exceeds 32 KiB".into());}
    let manifest:Manifest=serde_json::from_slice(&bytes).map_err(|e|format!("Invalid manifest: {e}"))?;
    manifest.validate()?;
    if dir.file_name().and_then(|n|n.to_str())!=Some(manifest.id.as_str()){return Err("Directory name must match extension ID".into());}
    // Fixed entrypoint, no manifest-controlled executable or command arguments.
    let executable=dir.join(if cfg!(windows){"worker.exe"}else{"worker"});
    ordinary(&executable,false)?;
    Ok(Entry{manifest,executable})
}
pub(crate) fn resolve(id:&str)->Result<Entry,String>{
    if id.is_empty()||id.len()>80||!id.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c==b'-'){return Err("Invalid extension ID".into());}
    let root=root()?;ordinary(&root,true)?;
    inspect(&root.join(id))
}
pub(crate) fn discover(root:&Path)->Result<Inventory,String>{
    match std::fs::symlink_metadata(root){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Inventory::default()),
        Err(e)=>return Err(e.to_string()),
        Ok(_)=>ordinary(root,true)?,
    }
    let mut inventory=Inventory::default();
    for (i,item) in std::fs::read_dir(root).map_err(|e|e.to_string())?.enumerate(){
        if i>=MAX_ENTRIES{inventory.rejected.push("Scan stopped after 256 directory entries".into());break;}
        match item{
            Ok(item)=>{let name=item.file_name().to_string_lossy().into_owned();match inspect(&item.path()){
                Ok(entry)=>inventory.entries.push(entry),
                Err(e)=>inventory.rejected.push(format!("{name}: {e}")),
            }}
            Err(e)=>inventory.rejected.push(format!("Unreadable entry: {e}")),
        }
    }
    inventory.entries.sort_by(|a,b|a.manifest.id.cmp(&b.manifest.id));
    Ok(inventory)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn discovery_is_read_only(){
        let root=std::env::temp_dir().join(format!("subloader-registry-test-{}-{:?}",std::process::id(),std::thread::current().id()));
        let _=std::fs::remove_dir_all(&root);
        assert!(discover(&root).unwrap().entries.is_empty());assert!(!root.exists());
        let good=root.join("example");std::fs::create_dir_all(&good).unwrap();
        std::fs::write(good.join("manifest.json"),r#"{"protocol_version":1,"id":"example","name":"Example","capabilities":["translate"]}"#).unwrap();
        std::fs::write(good.join(if cfg!(windows){"worker.exe"}else{"worker"}),b"not an executable").unwrap();
        std::fs::create_dir_all(root.join("broken")).unwrap();
        let inv=discover(&root).unwrap();assert_eq!(inv.entries.len(),1);assert_eq!(inv.rejected.len(),1);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
