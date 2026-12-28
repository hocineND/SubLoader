//! On-demand workers. No permanent threads or asynchronous runtime.
use std::{path::PathBuf,sync::mpsc::{self,Receiver}};
use crate::{model::Subtitle,providers::{search_all,download}};
pub(crate) type SearchResult=Result<(Vec<Subtitle>,String),String>;
pub(crate) type DownloadResult=Result<(u64,String,crate::storage::Saved),String>;
pub(crate) struct SearchJob {pub imdb:Option<String>,pub media:crate::model::Media,pub subdl:String,pub os:String,pub index:Option<PathBuf>,pub title:String,pub language:String,pub season:String,pub episode:String}
pub(crate) struct DownloadJob {pub generation:u64,pub subtitle:Subtitle,pub folder:PathBuf,pub os_key:String,pub blob:Option<PathBuf>,pub extract_archives:bool}
fn spawn<T:Send+'static>(job:impl FnOnce()->T+Send+'static,wake:impl FnOnce()+Send+'static)->Receiver<T>{
    let (tx,rx)=mpsc::channel();
    std::thread::spawn(move||{let _=tx.send(job());wake();});
    rx
}
pub(crate) fn search(job:SearchJob,wake:impl FnOnce()+Send+'static)->Receiver<SearchResult>{
    spawn(move||search_all(job.media,job.imdb.as_deref(),job.subdl.trim(),job.os.trim(),job.index,job.title.trim(),&job.language,&job.season,&job.episode),wake)
}
pub(crate) fn save(job:DownloadJob,wake:impl FnOnce()+Send+'static)->Receiver<DownloadResult>{
    spawn(move || {
        std::fs::create_dir_all(&job.folder).map_err(|e|format!("Cannot create subtitle folder: {e}"))?;
        let language=job.subtitle.language.clone();
        let saved=download(job.subtitle,job.folder,job.os_key.trim(),job.blob,job.extract_archives)?;
        Ok((job.generation,language,saved))
    },wake)
}
#[cfg(test)] mod tests{
    use super::*;
    #[test] fn worker_delivers_event(){
        let rx=spawn(||Ok::<_,String>("done".to_owned()),||{});
        assert!(matches!(rx.recv_timeout(std::time::Duration::from_secs(2)),Ok(Ok(s)) if s=="done"));
    }
}
