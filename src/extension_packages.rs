//! Import locally supplied worker ZIPs. Integrity is checked against an independently supplied SHA-256.
use std::{path::{Path,PathBuf},io::{Read,Write}};
use sha2::{Digest,Sha256};
use crate::extension_registry::{self,ordinary};
const LIMIT:u64=2*1024*1024*1024;
struct Stage(PathBuf);
impl Drop for Stage{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
fn hash(file:&mut std::fs::File)->Result<String,String>{
    let mut sha=Sha256::new();let mut buf=[0;65536];let mut total=0;
    loop{let n=file.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break;}total+=n as u64;if total>LIMIT{return Err("Package exceeds 2 GiB".into());}sha.update(&buf[..n]);}
    Ok(format!("{:x}",sha.finalize()))
}
// Enforce portable names before passing paths to Windows filesystem APIs.
fn safe_name(name:&str)->bool{
    let name=name.strip_suffix('/').unwrap_or(name);
    !name.is_empty()&&name.split('/').all(|part|{
        if part.is_empty()||part=="."||part==".."||part.ends_with(['.',' '])||part.chars().any(|c|c.is_control()||matches!(c,'\\'|':'|'<'|'>'|'"'|'|'|'?'|'*')){return false;}
        let stem=part.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
        if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"CONIN$"|"CONOUT$"){return false;}
        for prefix in ["COM","LPT"]{if let Some(n)=stem.strip_prefix(prefix){if matches!(n,"1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³"){return false;}}}
        true
    })
}
pub(crate) fn install(path:&Path,expected:&str)->Result<String,String>{
    let expected=expected.trim().to_ascii_lowercase();
    if expected.len()!=64||!expected.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Provide an independently verified SHA-256 checksum".into());}
    use std::io::Seek;
    let mut file=std::fs::File::open(path).map_err(|e|e.to_string())?;
    if hash(&mut file)?!=expected{return Err("Package checksum mismatch".into());}
    file.rewind().map_err(|e|e.to_string())?;
    let mut zip=zip::ZipArchive::new(file).map_err(|e|e.to_string())?;
    if zip.len()>256{return Err("Package contains too many files".into());}
    let mut manifest=String::new();
    zip.by_name("manifest.json").map_err(|_|"Package must contain a root manifest.json")?.take(32769).read_to_string(&mut manifest).map_err(|e|e.to_string())?;
    if manifest.len()>32768{return Err("Manifest too large".into());}
    let m:crate::extension_protocol::Manifest=serde_json::from_str(&manifest).map_err(|e|e.to_string())?;m.validate()?;
    let root=extension_registry::root()?;std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;ordinary(&root,true)?;
    let dest=root.join(&m.id);if dest.exists(){return Err("Extension already exists; remove or move it first".into());}
    let stage=root.join(format!(".stage-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));
    std::fs::create_dir(&stage).map_err(|e|e.to_string())?;let guard=Stage(stage.clone());
    let package=stage.join(&m.id);std::fs::create_dir(&package).map_err(|e|e.to_string())?;
    let mut total=0u64;
    for i in 0..zip.len(){
        let mut entry=zip.by_index(i).map_err(|e|e.to_string())?;
        let name=entry.name().map_err(|e|format!("Invalid ZIP entry name: {e}"))?.into_owned();
        if !safe_name(&name){return Err("Unsafe ZIP path".into());}
        let relative=entry.enclosed_name().ok_or("Unsafe ZIP path")?.to_owned();
        if relative.components().count()>8{return Err("Package path too deep".into());}
        if entry.unix_mode().is_some_and(|m|m&0o170000==0o120000){return Err("Symlinks are not allowed".into());}
        let out=package.join(relative);
        if entry.is_dir(){std::fs::create_dir_all(&out).map_err(|e|e.to_string())?;continue;}
        if entry.size()>LIMIT-total{return Err("Expanded package exceeds 2 GiB".into());}
        std::fs::create_dir_all(out.parent().ok_or("Missing parent")?).map_err(|e|e.to_string())?;
        let mut target=std::fs::OpenOptions::new().create_new(true).write(true).open(&out).map_err(|e|e.to_string())?;
        let n=std::io::copy(&mut entry.by_ref().take(LIMIT-total+1),&mut target).map_err(|e|e.to_string())?;
        total+=n;if total>LIMIT{return Err("Expanded package exceeds 2 GiB".into());}
        target.flush().map_err(|e|e.to_string())?;
    }
    extension_registry::inspect(&package)?;
    std::fs::rename(&package,&dest).map_err(|e|e.to_string())?;
    drop(guard);Ok(m.id)
}
// Move out of active discovery instead of recursively deleting user-supplied files.
pub(crate) fn remove(id:&str)->Result<String,String>{
    let entry=extension_registry::resolve(id)?;
    let dir=entry.executable.parent().ok_or("Invalid worker path")?;
    let root=extension_registry::root()?;let removed=root.parent().ok_or("Invalid root")?.join("removed-extensions");
    std::fs::create_dir_all(&removed).map_err(|e|e.to_string())?;ordinary(&removed,true)?;
    let target=removed.join(format!("{}-{}",id,std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));
    std::fs::rename(dir,&target).map_err(|e|e.to_string())?;Ok(format!("Moved to {}",target.display()))
}

// Explicit HTTPS package URL and independently supplied checksum. No provider keys,
// no redirects to plaintext, no execution during download/install.
pub(crate) fn download_install(url:&str,expected:&str,cancel:crate::extension_worker::Cancel,progress:std::sync::Arc<std::sync::atomic::AtomicU64>)->Result<String,String>{
    use std::sync::atomic::Ordering;
    let expected=expected.trim().to_ascii_lowercase();
    if expected.len()!=64||!expected.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Expected SHA-256 required".into());}
    let url=reqwest::Url::parse(url.trim()).map_err(|_|"Invalid package URL")?;
    let allowed=|u:&reqwest::Url|u.scheme()=="https"&&u.host_str().is_some()&&u.username().is_empty()&&u.password().is_none();
    if !allowed(&url){return Err("Use an HTTPS package URL without credentials".into());}
    let root=extension_registry::root()?;std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;ordinary(&root,true)?;
    let stage=root.join(format!(".download-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));
    std::fs::create_dir(&stage).map_err(|e|e.to_string())?;let _guard=Stage(stage.clone());
    let file=stage.join("package.zip");
    let client=reqwest::blocking::Client::builder().connect_timeout(std::time::Duration::from_secs(15)).timeout(std::time::Duration::from_secs(1800)).redirect(reqwest::redirect::Policy::custom(move|a|{if a.previous().len()>=5||!allowed(a.url()){a.error("Unsafe redirect")}else{a.follow()}})).build().map_err(|_|"Download client failed")?;
    let mut response=client.get(url).send().map_err(|_|"Package download failed")?.error_for_status().map_err(|_|"Package server returned an error")?;
    if response.content_length().is_some_and(|n|n>LIMIT){return Err("Package exceeds 2 GiB".into());}
    let mut out=std::fs::OpenOptions::new().create_new(true).write(true).open(&file).map_err(|e|e.to_string())?;
    let mut bytes=[0u8;65536];let mut total=0u64;let mut digest=Sha256::new();
    loop{
        if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        let n=response.read(&mut bytes).map_err(|_|"Download read failed")?;
        if n==0{break;}
        total+=n as u64;if total>LIMIT{return Err("Package exceeds 2 GiB".into());}
        out.write_all(&bytes[..n]).map_err(|e|e.to_string())?;digest.update(&bytes[..n]);progress.store(total,Ordering::Release);
    }
    out.sync_all().map_err(|e|e.to_string())?;drop(out);
    if format!("{:x}",digest.finalize())!=expected{return Err("Package checksum mismatch".into());}
    if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
    install(&file,&expected)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn portable_names(){
        for n in ["worker.exe","manifest.json","models/en-ar/model.bin","models/"]{assert!(safe_name(n),"{n}");}
        for n in ["../worker.exe","/worker.exe","a//b","a\\b","a:b","CON","nul.txt","COM1.dat","LPT²","a/aux.bin","model.","model ","a?b","a/./b","CONIN$"]{assert!(!safe_name(n),"{n}");}
    }
}
