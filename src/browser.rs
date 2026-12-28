//! An unpacked browser extension is separate from the desktop worker protocol.
use std::{
    io::{Cursor, Write},
    path::Path,
};
const FILES: [(&str, &[u8]); 21] = [
    ("manifest.json", include_bytes!("../browser/manifest.json")),
    (
        "automatic-access.mjs",
        include_bytes!("../browser/automatic-access.mjs"),
    ),
    ("automatic.mjs", include_bytes!("../browser/automatic.mjs")),
    ("captions.mjs", include_bytes!("../browser/captions.mjs")),
    ("context.mjs", include_bytes!("../browser/context.mjs")),
    ("controls.mjs", include_bytes!("../browser/controls.mjs")),
    ("detector.js", include_bytes!("../browser/detector.js")),
    ("formats.mjs", include_bytes!("../browser/formats.mjs")),
    ("frames.mjs", include_bytes!("../browser/frames.mjs")),
    ("icon.png", include_bytes!("../browser/icon.png")),
    (
        "library-page.mjs",
        include_bytes!("../browser/library-page.mjs"),
    ),
    ("library.css", include_bytes!("../browser/library.css")),
    ("library.html", include_bytes!("../browser/library.html")),
    ("library.mjs", include_bytes!("../browser/library.mjs")),
    ("overlay.js", include_bytes!("../browser/overlay.js")),
    ("playback.js", include_bytes!("../browser/playback.js")),
    ("player.js", include_bytes!("../browser/player.js")),
    ("popup.css", include_bytes!("../browser/popup.css")),
    ("popup.html", include_bytes!("../browser/popup.html")),
    ("popup.mjs", include_bytes!("../browser/popup.mjs")),
    (
        "preferences.js",
        include_bytes!("../browser/preferences.js"),
    ),
];

fn package() -> std::io::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in FILES {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}
pub fn save(path: &Path) -> Result<(), String> {
    if path
        .extension()
        .is_none_or(|e| !e.eq_ignore_ascii_case("zip"))
    {
        return Err("Choose a .zip filename.".into());
    }
    let bytes = package().map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    if let Err(e) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_has_only_static_browser_files() {
        let mut zip = zip::ZipArchive::new(Cursor::new(package().unwrap())).unwrap();
        assert_eq!(zip.len(), FILES.len());
        for (name, expected) in FILES {
            let mut data = vec![];
            std::io::Read::read_to_end(&mut zip.by_name(name).unwrap(), &mut data).unwrap();
            assert_eq!(data, expected);
        }
        let manifest: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap();
        assert_eq!(
            manifest["permissions"],
            serde_json::json!(["activeTab", "scripting", "contextMenus", "storage"])
        );
        assert_eq!(manifest["version"], "2.0.0");
        assert_eq!(manifest["background"]["service_worker"], "context.mjs");
        assert_eq!(manifest["background"]["type"], "module");
        assert!(manifest.get("optional_permissions").is_none());
        assert!(manifest.get("host_permissions").is_none());
        assert_eq!(
            manifest["optional_host_permissions"],
            serde_json::json!(["http://*/*", "https://*/*"])
        );
        assert!(manifest.get("content_scripts").is_none());
    }
    #[test]
    fn never_overwrite_an_existing_download() {
        let path =
            std::env::temp_dir().join(format!("subloader-browser-{}.zip", std::process::id()));
        save(&path).unwrap();
        let original = std::fs::read(&path).unwrap();
        assert!(save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        std::fs::remove_file(path).unwrap();
    }
}
