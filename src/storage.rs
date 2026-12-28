use std::path::PathBuf;

/// Exact create-new paths from this download, never a scan of the destination.
#[derive(Debug)]
pub(crate) struct Saved {
    pub origins: Vec<crate::inventory::Origin>,
    pub message: String,
    pub tracks: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

pub(crate) fn download_folder(base:&std::path::Path,title:&str,season:&str,episode:&str)->std::path::PathBuf{
    let clean:String=title.chars().map(|c|if c.is_control()||matches!(c,'/'|'\\'|':'|'*'|'?'|'"'|'<'|'>'|'|'){'_'}else{c}).take(100).collect();
    let clean=clean.trim_matches(|c|c==' '||c=='.');
    let clean=if clean.is_empty(){"Subtitles"}else{clean};
    let mut name=clean.to_owned();
    let stem=name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"){name.insert(0,'_');}
    let root=base.join(name);
    let episode=episode.parse::<u32>().ok().filter(|n|*n>0);
    match (season.parse::<u32>().ok(),episode) {
        (Some(s),Some(e))=>root.join(format!("Season {s:02}")).join(format!("S{s:02}E{e:02}")),
        (Some(s),None)=>root.join(format!("Season {s:02}")),
        (None,Some(e))=>root.join(format!("E{e:02}")),
        (None,None)=>root,
    }
}

// Use only parsed numbers from ZIP names. Never reproduce archive directories.
fn entry_folder(folder:&std::path::Path,name:&str)->PathBuf {
    if let Some((s,crate::result_tree::Group::Episode(e)))=crate::result_tree::parse_name(name) {
        let season=format!("Season {s:02}");
        if folder.file_name().and_then(|v|v.to_str())==Some(season.as_str()) {
            return folder.join(format!("S{s:02}E{e:02}"));
        }
    }
    folder.to_owned()
}
#[cfg(test)]
mod folder_tests{
    use super::*;
    #[test]fn groups_by_title_and_season(){
        let base=std::path::Path::new("Downloads");
        assert_eq!(download_folder(base,"Westworld","1",""),base.join("Westworld/Season 01"));
        assert_eq!(download_folder(base,"Westworld","1","2"),base.join("Westworld/Season 01/S01E02"));
        let season=download_folder(base,"Show (2026)","02","");
        assert_eq!(season,base.join("Show (2026)/Season 02"));
        assert_eq!(entry_folder(&season,"Show.S02E03.de.srt"),download_folder(base,"Show (2026)","2","3"));
        assert_eq!(entry_folder(&season,"Show.S01E03.srt"),season);
        assert_eq!(entry_folder(&season,"Show.S02E03E04.srt"),season);
        assert_eq!(download_folder(base,"Show","0","4"),base.join("Show/Season 00/S00E04"));
        assert_eq!(download_folder(base,"Interstellar","",""),base.join("Interstellar"));
        assert_eq!(download_folder(base,"../..","",""),base.join("_"));
        assert_eq!(download_folder(base,"CON","",""),base.join("_CON"));
    }
}
pub(crate) fn handle_archive(bytes: &[u8], folder: &std::path::Path, name: &str, extract: bool) -> Result<Saved,String> {
    use std::io::{Cursor,Write};
    if extract {
        let mut saved=extract_subtitles(bytes,folder)?;
        for origin in &mut saved.origins { origin.archive_name=name.chars().take(350).collect(); }
        return Ok(saved);
    }
    // Validate the archive structure without decompressing or altering the original bytes.
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e|format!("Invalid ZIP archive: {e}"))?;
    let stem=std::path::Path::new(name).file_stem().and_then(|s|s.to_str()).unwrap_or("subtitle");
    let stem:String=stem.chars().map(|c|if c.is_alphanumeric()||matches!(c,' '|'-'|'_'|'.'){c}else{'_'}).take(100).collect();
    let stem=stem.trim_matches(|c|c=='.'||c==' ');
    let stem=if stem.is_empty(){"subtitle"}else{stem};
    for n in 0..1000 {
        let filename = if n == 0 {
            format!("sub-{stem}.zip")
        } else {
            format!("sub-{stem}-{n}.zip")
        };
        let path = folder.join(&filename);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(e.to_string());
                }
                return Ok(Saved {
                    origins: vec![],
                    message: format!("Saved ZIP to {}", path.display()),
                    files: vec![path],
                    tracks: Vec::new(),
                });
            }
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e.to_string()),
        }
    }
    Err("Could not allocate a unique archive filename".into())
}
#[cfg(test)]
mod archive_tests {
    use super::*;
    use std::io::{Cursor,Write};
    #[test]
    fn original_archive_is_preserved_and_extraction_is_optional(){
        let folder=std::env::temp_dir().join(format!("subhunter-archive-test-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut writer=zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("sample.srt",zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(b"1\n00:00:00,000 --> 00:00:01,000\nHello\n").unwrap();
        let bytes=writer.finish().unwrap().into_inner();
        assert!(handle_archive(&bytes,&folder,"sample.zip",false).unwrap().tracks.is_empty());
        assert_eq!(std::fs::read(folder.join("sub-sample.zip")).unwrap(),bytes);
        handle_archive(&bytes,&folder,"sample.zip",false).unwrap();
        assert!(folder.join("sub-sample-1.zip").exists());
        assert!(!folder.join("sub-sample.srt").exists());
        let first = handle_archive(&bytes,&folder,"sample.zip",true).unwrap();
        let second = handle_archive(&bytes,&folder,"sample.zip",true).unwrap();
        assert_eq!(first.tracks,vec![folder.join("sub-sample.srt")]);
        assert_eq!(second.tracks,vec![folder.join("sub-sample-1.srt")]);
        assert!(folder.join("sub-sample.srt").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
fn extract_subtitles(bytes: &[u8], folder: &std::path::Path) -> Result<Saved,String> {
    use std::io::{Cursor, Read, Write};
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if archive.len() > 2000 { return Err("Too many archive entries".into()); }
    let mut origins = Vec::new();
    let mut notes = Vec::new();
    let mut tracks = Vec::new();
    let mut files = Vec::new();
    let mut count = 0;
    let mut total = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe) = entry.enclosed_name() else {
            continue;
        };
        let Some(name) = safe.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let extension = std::path::Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if extension == "nfo" && notes.len() < 32 && entry.size() <= 65536 {
            let mut note = Vec::new();
            if (&mut entry).take(65536).read_to_end(&mut note).is_ok() {
                notes.push(crate::inventory::note(&String::from_utf8_lossy(&note)));
            }
            continue;
        }
        if !matches!(extension.as_str(), "srt" | "ass" | "ssa" | "vtt" | "sub") { continue; }
        let mut data = Vec::new();
        (&mut entry).take(4 * 1024 * 1024 + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
        if data.len() > 4 * 1024 * 1024 { return Err("Subtitle exceeds 4 MiB".into()); }
        total += data.len();
        if total > 32 * 1024 * 1024 { return Err("Extracted subtitles exceed 32 MiB".into()); }
        let stem = std::path::Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("subtitle");
        let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' }).take(100).collect();
        let stem = stem.trim_matches(|c| c == '.' || c == ' ');
        // Prefix avoids Windows reserved device names; create_new never overwrites.
        let destination=entry_folder(folder,name);
        if destination!=folder {
            match std::fs::create_dir(&destination) {
                Ok(())=>(),
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>(),
                Err(e)=>return Err(format!("Cannot create episode folder: {e}")),
            }
            crate::extension_registry::ordinary(&destination,true)?;
        }
        let mut saved = false;
        for suffix in 0..1000 {
            let filename = if suffix == 0 { format!("sub-{stem}.{extension}") } else { format!("sub-{stem}-{suffix}.{extension}") };
            let path=destination.join(filename);
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    if let Err(e)=file.write_all(&data) {
                        drop(file);
                        let _=std::fs::remove_file(&path);
                        return Err(e.to_string());
                    }
                    origins.push(crate::inventory::Origin {
                        member: name.to_owned(),
                        archive_path: safe.to_string_lossy().chars().take(512).collect(),
                        ..Default::default()
                    });
                    files.push(path.clone());
                    if extension=="srt" { tracks.push(path); }
                    count += 1;
                    saved = true;
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        if !saved { return Err("Could not allocate a unique filename".into()); }
    }
    if count == 0 { return Err("No supported subtitle files in archive".into()); }
    for row in &mut origins {
        if let Some(info) = crate::inventory::matching_note(&notes, &row.member) {
            row.note = info;
        }
    }
    Ok(Saved {
        origins,
        message: format!("Saved {count} subtitle(s) to {}", folder.display()),
        tracks,
        files,
    })
}

