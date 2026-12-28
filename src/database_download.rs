//! Streaming download of user-selected, checksum-pinned SQLite files.
use std::{io::{Read,Write},path::{Path,PathBuf},sync::{Arc,atomic::{AtomicU64,Ordering}},time::Duration};
use sha2::{Sha256,Digest};
const MAX:u64=256*1024*1024*1024;
struct Partial(PathBuf);
impl Drop for Partial{fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
pub(crate) fn fetch(url:&str,sum:&str,target:&Path,index:bool,cancel:crate::extension_worker::Cancel,progress:Arc<AtomicU64>)->Result<PathBuf,String>{
    let sum=sum.trim().to_ascii_lowercase();
    if sum.len()!=64||!sum.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Expected SHA-256 must contain 64 hexadecimal digits".into());}
    let url=reqwest::Url::parse(url.trim()).map_err(|_|"Invalid URL")?;
    let allowed=|u:&reqwest::Url|u.scheme()=="https"&&u.host_str().is_some()&&u.username().is_empty()&&u.password().is_none();
    if !allowed(&url){return Err("HTTPS URL without credentials required".into());}
    if target.exists(){return Err("Destination already exists; choose a new file".into());}
    let parent=target.parent().ok_or("Missing destination folder")?;
    crate::extension_registry::ordinary(parent,true)?;
    let temp=parent.join(format!(".subloader-{}-{}.partial",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));
    let mut out=std::fs::OpenOptions::new().create_new(true).write(true).open(&temp).map_err(|e|e.to_string())?;
    let guard=Partial(temp.clone());
    let client=reqwest::blocking::Client::builder().connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(24*3600)).redirect(reqwest::redirect::Policy::custom(move|a|if a.previous().len()>=5||!allowed(a.url()){a.error("Unsafe redirect")}else{a.follow()})).build().map_err(|_|"Download client failed")?;
    let mut response=client.get(url).send().map_err(|_|"Database download failed")?.error_for_status().map_err(|_|"Database server returned an error")?;
    if response.content_length().is_some_and(|n|n>MAX){return Err("Database exceeds 256 GiB limit".into());}
    let mut total=0u64;let mut digest=Sha256::new();let mut buf=[0u8;65536];
    loop{
        if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
        let n=response.read(&mut buf).map_err(|_|"Database read failed")?;if n==0{break;}
        total+=n as u64;if total>MAX{return Err("Database exceeds 256 GiB limit".into());}
        out.write_all(&buf[..n]).map_err(|e|e.to_string())?;digest.update(&buf[..n]);progress.store(total,Ordering::Release);
    }
    out.sync_all().map_err(|e|e.to_string())?;drop(out);
    if format!("{:x}",digest.finalize())!=sum{return Err("Database checksum mismatch".into());}
    let (i,a)=crate::offline::inspect_database(&temp)?;
    if !(if index{i}else{a}){return Err("Downloaded file does not have the requested SQLite schema".into());}
    if cancel.load(Ordering::Acquire){return Err("Cancelled".into());}
    // Hard link is an atomic no-overwrite publication on the same filesystem.
    std::fs::hard_link(&temp,target).map_err(|e|format!("Cannot publish verified database: {e}"))?;
    drop(guard);Ok(target.to_path_buf())
}
