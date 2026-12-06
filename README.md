# SubHunter-RS

Early native Rust reimplementation inspired by [SubHunter](https://github.com/Hyzokaaa/SubHunter), by Hyzokaaa. GPL-3.0. Not a complete port.

## Current MVP
- Native egui desktop UI, no Python or WebView.
- SubDL title search, language, season and episode filters.
- Download and extract SRT, ASS, SSA, VTT and SUB files to a chosen folder. Existing files are not overwritten.
- Background network workers; API key held in memory only.
- Requires a personal SubDL API key.

## Build
Install stable Rust and run `cargo run --release`.
Windows CI produces an executable artifact when successful.

## Not yet implemented
Other providers, local video hash matching, automatic synchronization, SQLite offline database, saved settings and batch downloads.

The first version is untested against the live provider and needs CI and manual testing.
