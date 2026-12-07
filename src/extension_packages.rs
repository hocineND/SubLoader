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
        let name=entry.name().to_owned();
        if name.contains('\\')||name.contains(':')||name.split('/').any(|p|p==".."||p=="."){return Err("Unsafe ZIP path".into());}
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
