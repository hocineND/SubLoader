//! An unpacked browser extension is separate from the desktop worker protocol.
use std::{
    io::{Cursor, Write},
    path::Path,
};
const FILES: [(&str, &[u8]); 38] = [
    ("manifest.json", include_bytes!("../browser/manifest.json")),
    (
        "automatic-access.mjs",
        include_bytes!("../browser/automatic-access.mjs"),
    ),
    ("align.mjs", include_bytes!("../browser/align.mjs")),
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
    ("sync.css", include_bytes!("../browser/sync.css")),
    ("sync.html", include_bytes!("../browser/sync.html")),
    ("sync.mjs", include_bytes!("../browser/sync.mjs")),
    ("transfer.mjs", include_bytes!("../browser/transfer.mjs")),
    (
        "align-page.mjs",
        include_bytes!("../browser/align-page.mjs"),
    ),
    ("align.css", include_bytes!("../browser/align.css")),
    ("align.html", include_bytes!("../browser/align.html")),
    ("fallback.mjs", include_bytes!("../browser/fallback.mjs")),
    ("lexical.mjs", include_bytes!("../browser/lexical.mjs")),
    ("concepts.mjs", include_bytes!("../browser/concepts.mjs")),
    ("lexicon.mjs", include_bytes!("../browser/lexicon.mjs")),
    (
        "quick-sync.mjs",
        include_bytes!("../browser/quick-sync.mjs"),
    ),
    (
        "smart-align.mjs",
        include_bytes!("../browser/smart-align.mjs"),
    ),
    (
        "smart-sync.mjs",
        include_bytes!("../browser/smart-sync.mjs"),
    ),
    (
        "sync-worker.mjs",
        include_bytes!("../browser/sync-worker.mjs"),
    ),
    ("time-fit.mjs", include_bytes!("../browser/time-fit.mjs")),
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
        assert_eq!(manifest["version"], "2.3.1");
        assert_eq!(
            manifest["content_security_policy"]["extension_pages"],
            "script-src 'self'; object-src 'none'; connect-src http://127.0.0.1:11434"
        );
        let mut packaged: Vec<_> = FILES.iter().map(|(name, _)| name.to_string()).collect();
        packaged.sort();
        let mut assets: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/browser"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| {
                matches!(
                    name.rsplit('.').next(),
                    Some("mjs" | "html" | "css" | "json" | "js" | "png")
                )
            })
            .collect();
        assets.sort();
        assert_eq!(
            packaged, assets,
            "The browser ZIP must contain every extension asset"
        );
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

// Bundle this fixed set of browser modules for an offline review opened from
// disk. No remote imports or file access are needed to open the result.
pub(crate) fn timing_review(
    reference: &[crate::subtitle_text::Cue],
    wording: &[crate::subtitle_text::Cue],
    pins: &[(usize, usize)],
) -> Result<Vec<u8>, String> {
    let tracks = [reference, wording];
    for track in tracks {
        if track.is_empty()
            || track.len() > 12_000
            || track.iter().any(|c| {
                c.start_ms >= c.end_ms
                    || c.end_ms > 9_007_199_254_740_991
                    || c.text.trim().is_empty()
            })
            || track.windows(2).any(|p| p[0].start_ms > p[1].start_ms)
        {
            return Err(
                "Use two SRT files with 1–12,000 valid lines each, sorted by start time.".into(),
            );
        }
    }
    if pins
        .iter()
        .any(|&(i, j)| i >= reference.len() || j >= wording.len())
        || pins
            .windows(2)
            .any(|p| p[0].0 >= p[1].0 || p[0].1 >= p[1].1)
    {
        return Err("Invalid dialogue matches. Try saving without model suggestions.".into());
    }
    let data = tracks.map(|track| {
        track
            .iter()
            .map(|cue| (cue.start_ms, cue.end_ms, cue.text.as_str()))
            .collect::<Vec<_>>()
    });
    let json = serde_json::to_string(&(data, pins))
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    let mut js = String::new();
    for (exports, source) in [
        ("parse,maxBytes", include_str!("../browser/captions.mjs")),
        ("readSubtitle,encodings", include_str!("../browser/formats.mjs")),
        ("align", include_str!("../browser/align.mjs")),
        (
            "retime,toSrt,moveBoundary,joinNext,separate",
            include_str!("../browser/transfer.mjs"),
        ),
        ("", include_str!("../browser/sync.mjs")),
    ] {
        if !exports.is_empty() {
            js.push_str(&format!("const {{{exports}}} = (()=>{{\n"));
        }
        // Only single-line static imports and declaration exports occur here.
        for line in source.lines().filter(|l| !l.starts_with("import ")) {
            js.push_str(line.strip_prefix("export ").unwrap_or(line));
            js.push('\n');
        }
        if !exports.is_empty() {
            js.push_str(&format!("return {{{exports}}};\n}})();\n"));
        }
    }
    let css = include_str!("../browser/sync.css");
    let html=include_str!("../browser/sync.html").replace(
        r#"<link rel="stylesheet" href="sync.css">"#,
        &format!(r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><style>{css}</style>"#)
    ).replace(
        r#"<script type="module" src="sync.mjs"></script>"#,
        &format!(r#"<script type="application/json" id="embedded">{json}</script><script type="module">{js}</script>"#)
    );
    Ok(html.into_bytes())
}

#[cfg(test)]
mod timing_tests {
    use crate::subtitle_text::Cue;
    #[test]
    fn offline_review_binds_all_sync_imports() {
        let cue = [Cue { start_ms: 0, end_ms: 1200, text: "Hello".into() }];
        let html = String::from_utf8(super::timing_review(&cue, &cue, &[]).unwrap()).unwrap();
        for line in include_str!("../browser/sync.mjs").lines().filter(|l| l.starts_with("import ")) {
            let names = line.split_once('{').unwrap().1.split_once('}').unwrap().0;
            for name in names.split(',').map(str::trim) {
                assert!(html.lines().filter_map(|l| l.strip_prefix("const {"))
                    .filter_map(|l| l.split_once("} = (()=>{"))
                    .any(|(bindings, _)| bindings.split(',').any(|b| b.trim() == name)),
                    "Missing binding for {name}");
            }
        }
    }

    #[test]
    fn offline_review_contains_data_only_as_escaped_json() {
        let pair = [Cue {
            start_ms: 20,
            end_ms: 3100,
            text: "إيقاع </script><script>unexpected()</script> & Hallo".into(),
        }];
        let html =
            String::from_utf8(super::timing_review(&pair, &pair, &[(0, 0)]).unwrap()).unwrap();
        assert!(!html.contains("<script>unexpected"));
        assert!(!html.contains("src=\"sync.mjs\""));
        assert!(html.contains("function align("));
        assert!(html.contains("function retime("));
        let embedded = html
            .split_once("id=\"embedded\">")
            .unwrap()
            .1
            .split_once("</script>")
            .unwrap()
            .0;
        let restored: serde_json::Value = serde_json::from_str(embedded).unwrap();
        assert_eq!(restored[0][0][0][2], pair[0].text);
        assert!(super::timing_review(&pair, &pair, &[(1, 0)]).is_err());
    }
}
