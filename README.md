# SubHunter-RS

Early native Rust reimplementation inspired by [SubHunter](https://github.com/Hyzokaaa/SubHunter), by Hyzokaaa. GPL-3.0. Not a complete port.

## Current MVP
- Native egui desktop UI, no Python or WebView.
- SubDL and OpenSubtitles parallel title search, language, season and episode filters.
- Download and extract SRT, ASS, SSA, VTT and SUB files to a chosen folder. Existing files are not overwritten.
- Background network workers; API key held in memory only.
- Requires at least one personal provider API key. OpenSubtitles uses anonymous download allowance; account login is not implemented.

## Build
Install stable Rust and run `cargo run --release`.
Windows CI produces an executable artifact when successful.

## Not yet implemented
Additional providers, local video hash matching, automatic synchronization, SQLite offline database, saved settings and batch downloads.

The first version is untested against the live provider and needs CI and manual testing.
