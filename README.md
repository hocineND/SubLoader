# SubLoader

**Lightweight. Native. Local-first.**

A Windows subtitle downloader and toolbox written in Rust, with a Fluent-inspired native interface. Formerly SubHunter-RS.

[Releases](https://github.com/hocineND/SubHunter-RS/releases) · [Issues](https://github.com/hocineND/SubHunter-RS/issues)

## Download

The published prerelease [v0.7.0](https://github.com/hocineND/SubHunter-RS/releases/tag/v0.7.0) retains the previous name. The v0.9.0 release candidate adds the features below. Windows test builds are available through GitHub Actions for authorized repository users. See [Windows acceptance tests](docs/windows-acceptance.md) before publishing.

Run the standalone Windows x64 executable directly. No installer, Python, Electron or WebView2 is required. Preferences and credentials are stored per Windows user.

## Features

| Feature | Availability |
| --- | --- |
| SubDL and OpenSubtitles search and download | Implemented |
| Language, season, episode and provider filters | Implemented |
| Offline SQLite library | Implemented |
| Parallel searches and on-demand download workers | Implemented |
| Automatic ZIP extraction or archive preservation | Implemented |
| Automatic title/season/episode folders and duplicate-safe filenames | Implemented |
| Native vector icons and collapsible navigation | Implemented |
| System, light and dark themes | Implemented |
| Responsive search with Tree, Compact, Cards and Grid layouts | Implemented |
| Consistent settings cards and toggle switches | Implemented |
| SRT timing, bilingual merge, encoding conversion and cue editing | Implemented |
| Optional native Mica Alt | Experimental; Windows runtime validation pending |
| Optional translation worker protocol and extensions | Implemented; external compatible engine required |

## Getting started

1. Open Settings → Providers.
2. Enable online search and add a personal API key from [SubDL](https://subdl.com/panel/api) or [OpenSubtitles](https://www.opensubtitles.com/), or configure an offline library.
3. Save credentials. Online searches are opt-in.
4. Choose archive handling and an optional default destination in Settings → Downloads.
5. Search for a title, select language and optional season/episode, and download a result.

Downloads are organized by title and episode, e.g. `Downloads/Westworld S01E02`. ZIP archives can be retained or extracted to supported subtitle files (SRT, ASS, SSA, VTT and SUB). Uncompressed supported provider responses are saved directly.

## Subtitle toolbox (v0.8.0)

- Shift SRT timestamps forward or backward.
- Merge two subtitle tracks by timestamp overlap, retaining unmatched cues.
- Convert UTF-8, UTF-16 LE/BE, Windows-1252, Windows-1256 (Arabic) and Windows-1250 to UTF-8. Unicode BOMs are recognized automatically; legacy encodings require explicit selection.
- Preview results and edit individual cue text and timestamps, with text filtering, pagination and draft apply/revert.
- Export to a new file without overwriting existing files.

Input files are limited to 4 MiB, 50,000 cues and 64 KiB per cue. Merge work and merged/edited text are bounded (16 MiB text). Unsaved-edit confirmation protects ordinary closing/discarding; forced termination and automatic recovery are not covered. Insertion, deletion and bulk editing remain planned.

## Offline library

Obtain the metadata index `subtitles.db` (see [opensubs-db-search](https://github.com/Lowitle/opensubs-db-search)) and matching archive database `opensubs.db` separately. Select both under Library or Settings → Offline library. Databases are opened read-only; results are limited to 300. Large datasets are not bundled. Index creation from raw TSV is not implemented.

## Privacy and performance

- No telemetry, mandatory account or permanent background service.
- Online requests occur when online features are enabled and used.
- Preferences are stored in `%APPDATA%/SubLoader/settings.json`. On first use, existing SubHunter-RS preferences are imported if the new file does not exist. The old file is retained.
- API keys remain in Windows Credential Manager under the original service identifier for compatibility; no plaintext keys in settings JSON.
- Temporary workers keep network and subtitle processing off the UI thread.
- Future heavyweight AI models will be optional downloads and use separate on-demand processes.

## Roadmap

| Version | Focus | Status |
| --- | --- | --- |
| v0.7.0 | Native interface and download organization | Published under former name |
| v0.7.1 | Modular architecture, search redesign, development CI | Merged into main |
| v0.8.0 | Subtitle toolbox, UI consistency, SubLoader rebranding | Merged into main |
| v0.8.1 | Format conversion, cleaning, validation, synchronization | Merged; manual tests pending |
| v0.9.0 | Extensions and offline English/German → Arabic translation | In development |
| v1.0.0 | Stability, accessibility, touch UX and performance validation | Planned |

Media discovery is deferred. The Chrome extension is a separate future project.

Manual update checks are available under Settings → About. Private repository access requires an authorized read token (session only). No automatic installation or download verification is implemented.

## Build and contribute

Install stable Rust and Windows MSVC build tools.

```sh
cargo check --all-targets
cargo test
cargo run
cargo build --release
```

The optimized executable is `target/release/subloader.exe`. Development builds run checks and tests; main, manual executable builds and commits containing the test-exe marker also produce Windows artifacts. Keep changes on development branches and merge reviewed changes through pull requests.

The application separates UI, preferences, provider requests, archive storage, offline SQLite, update checking, temporary workers, subtitle parsing, encoding, editing and operations into focused modules. The extension protocol is a data-only foundation; process discovery, installation and execution are not yet implemented.

Live providers, credential persistence, configuration import and Windows visual behavior require manual regression testing. OpenSubtitles account login and video hash matching are not implemented.

## License and credits

GPL-3.0-only. Inspired by [SubHunter](https://github.com/Hyzokaaa/SubHunter) by Hyzokaaa; SubLoader is a native Rust reimplementation, not a complete port. Built with egui/eframe, fluent-egui, reqwest, rusqlite, encoding_rs and other open-source Rust libraries.

Mica Alt uses the Windows DWM system backdrop API (Windows 11 build 22621+) with solid fallback if the API fails. Enable it under Settings → Appearance. Rendering and compositor behavior require manual Windows testing; the default is solid.

## Advanced tools (v0.8.1 development)

Format conversion supports plain dialogue and timestamps between SRT, WebVTT, ASS and SSA. Styling, positioning, effects, cue identifiers and other metadata are not retained. ASS/SSA export uses a default style and rounds intervals outward to centiseconds. ASS drawing overrides are rejected rather than converted to text. Native Windows tests and real-world format fixtures remain necessary.

SRT cleaning offers optional trailing ASCII whitespace trimming, exact duplicate removal (identical dialogue and timestamps), and stable chronological sorting. It preserves repeated dialogue at different times, tags, accessibility captions and leading indentation. Preview reports the number of modified or removed cues; export renumbers cues and writes a new UTF-8 SRT. Advertisement/credit detection is not implemented.

Read-only SRT validation reports malformed timestamps, nonpositive durations, empty dialogue, invalid or nonsequential numbering, out-of-order cues, exact duplicates, overlaps and heuristic readability warnings (0.5–7 seconds, >20 Unicode characters/second including markup). Blank lines delimit blocks, so malformed separators can affect recovery. Findings include block and line references; up to 2,000 details are displayed, with aggregate counts. No automatic repair. Reference-based synchronization is implemented below.

Reference synchronization (SRT) estimates a global offset and optionally linear drift using unique, normalized, same-language dialogue matches. It requires six consistent anchors, at least 80% agreement within 350 ms, and a 30-second span (two minutes for drift). Drift is limited to ±10% and offset to ±10 minutes. Unreliable estimates or negative adjusted timestamps are rejected. No audio/video decoding, cross-language alignment or scene-dependent correction. The preview reports the estimate and match statistics; export creates a new file without removing cues.

### v0.8.1 stabilization

Regression coverage includes malformed WebVTT headers, literal brackets, ASS position overrides, centisecond rounding, partial synchronization coverage, missing SRT separators and capped diagnostic lists. Synchronization rejects estimates supported only by a small fragment of the source timeline and timestamps outside seven days. Format exports have a conservative 40 MiB allocation budget; SRT-only tools reject other extensions. These are algorithmic limits, not measured process RAM figures. Manual Windows tests and representative media fixtures remain necessary.

## v0.9.0 extension discovery

The Extensions workspace can explicitly scan `%APPDATA%/SubLoader/extensions/`. A staged extension directory must match its manifest ID and contain `manifest.json` and a regular `worker.exe` (Windows) or `worker` (other platforms). Manifest protocol version 1 supports the translate capability. Discovery is read-only and bounded to 256 entries and 32 KiB per manifest; symbolic links and Windows reparse points at inspected paths are rejected. A discovered entry is NOT trusted, authenticated, installed by SubLoader, or executable-tested. No worker is launched, no model is downloaded, and no credentials are transferred. Future execution must have explicit user authorization and revalidate the selected package; separate process execution alone is not a security sandbox. Manual regression testing for v0.8.1 remains pending despite its merge.

### Worker lifecycle (v0.9.0 development)

Explicitly approved local workers can be tested using a one-shot JSON-line protocol handshake over stdin/stdout. The selected ID and fixed executable are revalidated before launch. The worker receives a restricted environment, no API credentials, and no subtitle contents during this test. Response size is capped at 32 KiB, timeout is 10 seconds, and cancellation is supported. A child guard kills and waits for the direct child on return. This is not a security sandbox, does not verify binaries cryptographically, and does not yet guarantee process-tree cleanup (including abrupt host exit). Run only trusted local workers. Translation requests and managed package installation remain pending.

### Responsive UI overhaul (v0.9.0 development)

Search supports one or more selected languages, stored using the existing language preference. Each enabled provider queries languages sequentially within its temporary worker (at most three provider workers). Every result carries its requested language and supports post-search filtering. Compact, full-width cards and responsive grid views are persisted. Search filters use four, two or one columns based on content width; result grids use one to four columns. Results prioritize release name, language and provider, with archive details in hover tooltips. Shared card margins are reduced and settings controls use a bounded right column. Actual Windows rendering, provider behavior and keyboard/touch accessibility require manual testing.

## v0.9.0 translation and package workflow

Library links to the upstream database instructions. Extensions accepts a local ZIP with independently obtained SHA-256, root manifest.json and worker.exe plus optional model files. The archive is verified, extracted to staging, bounded to 256 entries and 2 GiB compressed/expanded, and moved into the extension directory; removal moves the extension out of active discovery without destroying its files. No official runtime or model package is published and no remote automatic downloader is enabled. The checksum verifies integrity against the supplied value, not publisher identity. Only trusted packages should be run.

Translate supports EN→AR and DE→EN→AR through a compatible protocol-v1 worker, with batches of up to 32 cues, cancellation, 180-second request timeout, validation of response IDs/counts and UTF-8 SRT export preserving timestamps. Bilingual output keeps the original dialogue above the translation. A new process is launched per batch/stage in this initial implementation, which can be slow for neural models; a persistent worker session and real engine benchmarks are pending. The worker must handle a single JSON request on stdin and return a single JSON line on stdout. No actual model is bundled. The external process is not a security sandbox. Manual integration tests with a real translation engine remain pending.

### Default series tree

New configurations default to Tree view. Results are grouped by season and episode using available provider metadata or conservative filename patterns; season packs and multi-episode releases have separate groups, and unclassified results remain visible. Movies without recognized episode metadata display regular left-aligned cards. Existing saved layout choices are respected. Other views remain available. Group counts represent only returned results, not a complete episode catalogue; provider search limits remain unchanged. Downloads use recognized season and episode folders. Release labels are explicitly left-aligned in all views.

### Persistent translation worker

Translation now starts one protocol-v1 JSON-lines worker per subtitle job, sends handshake followed by sequential requests with unique IDs, and shuts down the direct child at job completion, failure or cancellation. Worker packages must keep stdin open and respond to multiple requests; the previous one-shot worker convention is no longer sufficient. This is not a sandbox or process-tree cleanup guarantee. Actual neural model performance remains to be verified.

### Guided database discovery and remote extension import

Library can inspect up to 256 entries in a selected folder for compatible read-only SQLite schemas and let the user choose detected files. It does not download the archive or generate the index. Extensions accepts explicit HTTPS ZIP URLs and independently supplied SHA-256 checksums, streams to staging with a 2 GiB cap, verifies before import and exposes byte progress/cancellation. Cancellation is cooperative and can be delayed by blocking network reads or final installation. The existing model package publication gap remains; arbitrary downloaded code is not trusted automatically or launched during installation.

### Direct database download
Library can stream a trusted direct SQLite HTTPS URL with independently supplied SHA-256 to a chosen local path, verify the expected schema and publish without overwriting existing files (requires hard-link support). Up to 256 GiB, cancellation between reads, no automatic torrent/TSV conversion or official prebuilt index URL. Failed downloads are removed on normal error exits; forced termination may leave a partial file. Select the verified database from detected results.

## v0.9.0 release scope

The release candidate includes multi-language search, season/episode tree navigation, expanded subtitle tools, database detection and checksum-verified direct database downloads, extension package installation, and a persistent external translation worker interface. An actual neural runtime and downloadable model catalogue are deferred: no bundled AI engine or one-click AI installation is claimed. Database URLs and SHA-256 values must be obtained independently from a trusted source. The release workflow is manual tag-driven, not triggered by merging a branch. Automated CI is not a substitute for the Windows acceptance tests.
