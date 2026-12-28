//! Read-only access to the OpenSubtitles dump and its separate FTS5 index.
use rusqlite::{Connection, OpenFlags, params};
use std::path::Path;
use crate::model::Subtitle;

fn open(path: &Path) -> Result<Connection,String> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e|e.to_string())?;
    c.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;").map_err(|e|e.to_string())?;
    Ok(c)
}
pub(crate) fn inspect_database(path:&Path)->Result<(bool,bool),String>{
    let c=open(path)?;
    let index=c.prepare("SELECT s.IDSubtitle,s.MovieName,s.MovieReleaseName,s.SeriesSeason,s.SeriesEpisode,s.ISO639,s.SubAddDate FROM subs_fts JOIN subtitles s ON s.IDSubtitle=subs_fts.rowid LIMIT 0").is_ok();
    let archive=c.prepare("SELECT num,file FROM subz LIMIT 0").is_ok();
    Ok((index,archive))
}
pub fn search(index: &Path, title: &str, lang: &str, season: &str, episode: &str) -> Result<Vec<Subtitle>,String> {
    let c=open(index)?;
    let tokens=title.split_whitespace().map(|t|format!("\"{}\"",t.replace('"',"\"\""))).collect::<Vec<_>>().join(" ");
    if tokens.is_empty(){return Ok(vec![]);}
    let season=season.parse::<i64>().ok();
    let episode=episode.parse::<i64>().ok();
    let mut stmt=c.prepare("SELECT s.IDSubtitle, s.MovieName, COALESCE(s.MovieReleaseName,''), COALESCE(s.SeriesSeason,0), COALESCE(s.SeriesEpisode,0)
        FROM subs_fts JOIN subtitles s ON s.IDSubtitle=subs_fts.rowid
        WHERE subs_fts MATCH ?1 AND lower(s.ISO639)=?2
        AND (?3 IS NULL OR s.SeriesSeason=?3)
        AND (?4 IS NULL OR s.SeriesEpisode=?4)
        ORDER BY s.SubAddDate DESC, s.IDSubtitle DESC LIMIT 2000").map_err(|e|e.to_string())?;
    let rows=stmt.query_map(params![tokens,lang.to_ascii_lowercase(),season,episode],|r|{
        let id:i64=r.get(0)?;
        let name:String=r.get(1)?;
        let release:String=r.get(2)?;
        let s:i64=r.get(3)?;
        let e:i64=r.get(4)?;
        let label=if s>0{format!("{name} S{s:02}E{e:02} {release}")}else{format!("{name} {release}")};
        Ok(Subtitle{media:Default::default(),release_name:label,season:if s>0||e>0{u32::try_from(s).ok()}else{None},episode:if e>0{u32::try_from(e).ok()}else{None},language:lang.to_ascii_uppercase(),name,url:String::new(),os_id:None,offline_id:Some(id),..Default::default()})
    }).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
pub fn extract(blob: &Path,id:i64,folder:&Path,extract_archives:bool,cancel:&std::sync::atomic::AtomicBool)->Result<crate::storage::Saved,String>{
    let c=open(blob)?;
    let data:Vec<u8>=c.query_row("SELECT file FROM subz WHERE num=?1 AND length(file)<=26214400",params![id],|r|r.get(0)).map_err(|e|format!("Subtitle archive unavailable: {e}"))?;
    crate::providers::checkpoint(cancel)?;
    crate::storage::handle_archive(&data,folder,&format!("offline-{id}"),extract_archives)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_index(){
        let path=std::env::temp_dir().join(format!("subhunter-test-{}.sqlite",std::process::id()));
        let _=std::fs::remove_file(&path);
        let c=Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE subtitles(IDSubtitle INTEGER PRIMARY KEY,MovieName TEXT,MovieReleaseName TEXT,SeriesSeason INTEGER,SeriesEpisode INTEGER,ISO639 TEXT,SubAddDate TEXT);
        CREATE VIRTUAL TABLE subs_fts USING fts5(MovieName,MovieReleaseName);
        INSERT INTO subtitles VALUES(1,'Westworld','1080p',1,2,'de','2022-01-01');
        INSERT INTO subs_fts(rowid,MovieName,MovieReleaseName) VALUES(1,'Westworld','1080p');").unwrap();
        drop(c);
        let rows=search(&path,"Westworld","DE","1","2").unwrap();assert_eq!(rows.len(),1);assert_eq!(rows[0].language,"DE");
        assert!(search(&path,"Westworld","EN","1","2").unwrap().is_empty());
        assert!(search(&path,"Westworld","DE","1","3").unwrap().is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
