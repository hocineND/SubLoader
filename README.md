# SubHunter-RS

Early native Rust reimplementation inspired by [SubHunter](https://github.com/Hyzokaaa/SubHunter), by Hyzokaaa. GPL-3.0. Not a complete port.

## Current MVP
- Native egui desktop UI, no Python or WebView.
- SubDL and OpenSubtitles parallel title search, language, season and episode filters.
- Search a local FTS5 index and extract archives from an OpenSubtitles dump without an API key.
- Download and extract SRT, ASS, SSA, VTT and SUB files to a chosen folder. Existing files are not overwritten.
- Background network workers; API key held in memory only.
- Requires at least one personal provider API key. OpenSubtitles uses anonymous download allowance; account login is not implemented.

## Build
Install stable Rust and run `cargo run --release`.
Windows CI produces an executable artifact when successful.

## Not yet implemented
Additional providers, local video hash matching, automatic synchronization, saved settings and batch downloads.

The first version is untested against the live provider and needs CI and manual testing.

## Offline mode (v0.4.0)

Obtain the metadata index `subtitles.db` (schema documented by [opensubs-db-search](https://github.com/Lowitle/opensubs-db-search)) and the matching archive database `opensubs.db` separately. The application does not bundle these large datasets. Open Offline databases, select both files, leave provider keys blank and search by title, language, season or episode. Both databases are opened read-only. Results are limited to 300. Index creation from raw TSV is not yet built into this app. A fixture test checks search filtering; real dump extraction still needs testing.

## Interface refresh (v0.5.0)

Search-first layout, separate provider settings, dark/light themes, larger controls, result filtering and scrollable result cards. Settings are still session-only. Visual and touch testing on Windows is pending.

## Fluent and local-first (v0.6.0)

Fluent-egui 0.1.1 with eframe 0.35. Online searches are opt-in. Preferences are stored locally under APPDATA/SubHunter-RS/settings.json and Windows provider credentials use Windows Credential Manager. Save credentials in Settings > Providers. The local library remains read-only. System/light/dark themes, compact controls, remembered window size and default download folder are supported. This iteration requires compilation and Windows runtime validation. History, batch downloads, preview, icons and custom title bar are not yet implemented.
