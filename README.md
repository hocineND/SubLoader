# SubHunter-RS

A lightweight, local-first Windows subtitle downloader and evolving subtitle toolbox, written in Rust with a Fluent-inspired native desktop interface.

[Releases](https://github.com/hocineND/SubHunter-RS/releases) · [Issues](https://github.com/hocineND/SubHunter-RS/issues)

## Download

The current published prerelease is [v0.7.0](https://github.com/hocineND/SubHunter-RS/releases/tag/v0.7.0). Download the standalone Windows x64 EXE and run it directly. No installer, Python, Electron or WebView2 is required.

The executable is standalone, not fully portable: preferences and provider credentials are stored using Windows user-local facilities.

## Features

| Feature | Status |
| --- | --- |
| SubDL and OpenSubtitles title search | Implemented |
| Language, season and episode filters | Implemented |
| Parallel provider searches and background download workers | Implemented |
| Offline SQLite subtitle library | Implemented |
| Automatic ZIP extraction or original archive preservation | Implemented |
| Automatic title, season and episode download folders | Implemented |
| Duplicate-safe output filenames | Implemented |
| System, light and dark themes | Implemented |
| Native vector icons and collapsible sidebar | Implemented |
| Compact and card-style results | Implemented |
| Persistent preferences and Windows Credential Manager | Implemented |
| Vertical icon-based settings panel | Development branch / upcoming |
| Subtitle tools, translation and extension workspace | Coming soon |

Live provider downloads, real-world database compatibility, credential persistence and visual behavior still need manual Windows regression testing. OpenSubtitles account login and video hash matching are not implemented.

The development search view uses a compact icon-triggered search bar, provider selection, a responsive filter row and automatic collapse after successful results. The header restores the previous search controls; empty or failed searches stay expanded.

## Getting started

1. Open Settings → Providers.
2. Enable online search if desired and enter a personal API key from [SubDL](https://subdl.com/panel/api) or [OpenSubtitles](https://www.opensubtitles.com/).
3. Save credentials. Online searches are opt-in; a configured offline library can be used without API keys.
4. Choose a default destination and archive handling in Settings → Downloads, or choose a destination each time.
5. Search for a title, choose the language and optional season/episode, and download a result.

Downloads are organized into folders such as `Downloads/Westworld S01` or `Downloads/Westworld S01E02`. ZIP archives can be retained unchanged or extracted to supported subtitle files (SRT, ASS, SSA, VTT and SUB). Uncompressed provider responses are saved directly.

## Offline library

Obtain the metadata index `subtitles.db` (see [opensubs-db-search](https://github.com/Lowitle/opensubs-db-search)) and matching archive database `opensubs.db` separately. Select both under Library or Settings → Offline library. Both databases are opened read-only; results are limited to 300. Large datasets are not included. Index creation from raw TSV is not yet implemented.

## Privacy and design principles

- Local-first; no telemetry, mandatory account or permanent background service.
- Preferences are saved in `%APPDATA%/SubHunter-RS/settings.json`.
- Provider API keys are stored in Windows Credential Manager, not in the settings JSON.
- Online requests are performed when online functionality is enabled and used.
- Keep the interface responsive through temporary worker threads.
- Future heavyweight AI extensions should run as separate, on-demand processes.
- Avoid unnecessary dependencies, elaborate download queues and bundled AI models.

## Roadmap

| Version | Focus | Status |
| --- | --- | --- |
| v0.7.0 | Fluent UI, icons, layouts, download organization | Published prerelease |
| v0.7.1 | Modular refactoring, vertical settings, development CI | Merged into main |
| v0.8.0 | Bilingual merging, timing correction, encoding conversion, preview/editor | In development |
| v0.8.1 | Format conversion, cleaning, validation, synchronization | Planned |
| v0.9.0 | Downloadable extensions and offline English/German → Arabic translation | Planned |
| v1.0.0 | Stability, accessibility, touch UX and performance validation | Planned |

The initial bilingual merger uses an original timestamp-boundary sweep implementation. Offline translation models and their runtime will be optional downloads, not part of the core executable. Manual GitHub release checking is implemented on the development branch under Settings → About. Private repository access requires a user-supplied fine-grained read token (session only); no token is embedded or saved. The checker supports numeric x.y.z release tags, with GitHub prerelease filtering, and opens the release page for manual download. Automatic checks, download verification and self-replacement are not implemented.

## Development architecture

The v0.7.1 refactoring branch separates existing responsibilities:

```text
src/
  main.rs          Entry point
  app.rs           Application state, UI and event handling
  model.rs         Shared subtitle result model
  providers.rs     Online provider APIs and orchestration
  offline.rs       Read-only SQLite library
  storage.rs       Archive handling and folder organization
  preferences.rs   Local settings and credentials
  theme.rs         Fluent styling and reusable UI components
  icons.rs         Native vector icons
  settings_ui.rs   Settings navigation and content
  coming_soon.rs   Planned feature placeholders
  workers.rs       On-demand background jobs
  search_ui.rs     Search and result views
  subtitle_text.rs Shared SRT cue model and parser foundation
  updates.rs       Manual GitHub release metadata checker
  extension_protocol.rs  Versioned data-only worker protocol
```

Search views and background workers are separated. A strict UTF-8 SRT parser foundation is present with round-trip tests; the feature branch adds timing, merging and encoding conversion; individual cue editing is implemented on the feature branch; other formats remain planned. A versioned JSON extension protocol and manifest validation exist; actual process isolation, installation, discovery and translation execution are not implemented.

## Build and contribute

Install stable Rust and the Windows MSVC build tools. From the repository root:

```sh
cargo check
cargo test
cargo run
cargo build --release
```

The optimized executable is at `target/release/subhunter-rs.exe`.

Development occurs on dedicated branches; the current refactoring branch is [refactor/v0.7.1](https://github.com/hocineND/SubHunter-RS/tree/refactor/v0.7.1). Related file changes are committed atomically. Branch CI uses Rust dependency caching and cancels superseded builds. Development branches run cargo check and tests; optimized executables are built on main or through a manual workflow dispatch or an explicit [test-exe] marker in a development commit message. The first modular refactoring build passed on Windows; manual regression testing remains pending. Keep main for reviewed changes and use pull requests before merging.

## License and credits

GPL-3.0-only. Inspired by [SubHunter](https://github.com/Hyzokaaa/SubHunter) by Hyzokaaa; this is a native Rust reimplementation, not a complete port. Built with egui/eframe, fluent-egui, reqwest, rusqlite and other open-source Rust libraries.

## v0.8.0 feature branch

Initial Tools workspace supports UTF-8 SRT timing offsets and bilingual timestamp-overlap merging, with local preview and save-as to a new file. Unmatched cues are retained; source files are never overwritten. Encoding conversion supports UTF-8, UTF-16 LE/BE, Windows-1252, Windows-1256 (Arabic) and Windows-1250 (Central Europe). Unicode BOMs are detected automatically; ambiguous legacy encodings require explicit selection. Conversion exports UTF-8 without rewriting subtitle text structure. Timing and merging also accept these input encodings independently. The cue editor supports individual text and timestamp edits, validation, text filtering, paginated browsing, draft apply/revert and UTF-8 save-as. Insertion, deletion and bulk editing remain planned. This branch is experimental and requires manual validation.

Toolbox safety limits: 4 MiB per input file, 50,000 cues, 64 KiB per cue, bounded merge overlap/work and 16 MiB merged or edited text. The editor asks before discarding unsaved changes or closing the app. Export creates a new file, flushes it, and attempts to remove incomplete output on write failure. Forced termination is not protected; no automatic recovery is implemented.
