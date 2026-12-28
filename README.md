# <img src="assets/app/SubLoader.png" width="40" height="40" alt="" align="absmiddle"> SubLoader

**Lightweight. Native. Local-first.**

A Windows subtitle downloader and toolbox written in Rust, with a Fluent-inspired native interface. Formerly SubHunter-RS.

[Handbook](docs/README.md) · [Releases](https://github.com/hocineND/SubLoader/releases) · [Issues](https://github.com/hocineND/SubLoader/issues) · [Windows builds](https://github.com/hocineND/SubLoader/actions)

## Download

SubLoader v1.0.0 is the first stable-core release candidate. The release candidate is frozen pending acceptance and security review. This handbook also describes later features on `dev`. The published v0.7.0 prerelease retains the former name. [Windows test builds](docs/update-distribution.md#upgrade-an-older-copy) can be downloaded without a GitHub account.

Windows x64 builds use a per-user Inno Setup installer. The installer provides Start menu and optional desktop shortcuts plus standard Windows uninstall support. Uninstall preserves user configuration, credentials, databases, extensions and downloads. No Python, Electron or WebView2 is required by the core application. Publication remains on hold pending resolution of the reported Defender detection and manual acceptance tests. Builds are unsigned; do not bypass operating-system security warnings.

## Features

### Search and download

- SubDL, OpenSubtitles, experimental SubSource, local SRT folders and offline SQLite search.
- Multiple languages, provider, season and episode filters.
- Adaptive result rows with optional season/episode grouping and compact density.
- Season packs, multi-episode releases and unclassified results remain visible.
- Parallel provider searches, automatic subtitle extraction or archive preservation.
- Organized download folders and duplicate-safe filenames.

### Subtitle editor on dev

Press **Ctrl+3** to open **Editor**. Drop one subtitle onto the grid to edit it, or drop two to start in **Dual**. The toolbar sits below the grid and above the timeline. **Dual** (Ctrl+D) shows or hides the second track while keeping your work.

Drag a German cue onto its Arabic translation, even several rows away. For a group, hold Ctrl, click consecutive cues in each column and release Ctrl. The editable cues immediately take the reference start and end times. **Smart Sync** previews exact matches, splits and merges for the rest of the track. Check uncertain groups before choosing **Apply Sync**. [Try the German and Arabic example](docs/editor-buttons.md#match-lines-in-dual-mode).

![Matching the first German cue to the second Arabic cue in the desktop editor](docs/images/editor.png)

The playback clock also works without media. Video and waveform preview use optional local FFmpeg and ffprobe executables. Audio playback also needs ffplay. No media tools are installed by SubLoader.

- [**SDH**](docs/editor-buttons.md#sdh-speakers-and-sound-descriptions) identifies sound effects and music, keeps missing translations blank, and previews both languages in each speaker’s colour and position. Export a styled ASS copy to keep the layout.
- Use **Timing** for delay and speed, **Validate** to jump to problems and **More → Clean** to preview cleanup.
- **Encoding** controls how files open. **Format** and **Export** save a new copy. Conversion keeps dialogue and timing but can discard styling and placement.
- **Translate** opens a dialog with the current working copy. A translation can become a new editable track or help [align an existing pair](docs/user-flows.md#local-models).

### Interface

Bundled Microsoft Fluent System Icons, collapsible navigation, responsive controls, progress indicators, System/Light/Dark themes and optional Mica Alt. Mica Alt requires Windows 11 build 22621 or later; a solid background is used when unavailable.

Choose **Settings → Appearance → Control size** for Standard, Touch or Compact controls. Ctrl+4 opens the Translate dialog. Ctrl+7 opens Dual in Editor. Ctrl+8 opens Downloads. Ctrl+F focuses the title field on Search. See the [interface and accessibility review](docs/ui-accessibility.md) for the ISO 9241 design references, checks and known limits.

## Match a video on dev

In **Search**, drop one movie or episode or press **Ctrl+O**. Check the detected title and year, choose **DE** and **AR**, then select **Find subtitles**. Choose **Save 2 and review** or **Review pair** to open a matching pair in the editor. Strong timing matches can trigger a reversible preview. [How video matching works](docs/user-flows.md#match-a-video).

## Getting started

See the [navigation map](docs/README.md#where-each-sidebar-button-goes) and [button reference](docs/interactions.md) for shortcuts, destinations and recovery steps.

1. Open Settings → Providers.
2. Enable online search and enter your personal API key from [SubDL](https://subdl.com/panel/api), [OpenSubtitles](https://www.opensubtitles.com/) or [SubSource](https://subsource.net/api-docs). Alternatively, choose a local subtitle folder or set up **Settings → Offline search**.
3. Save credentials and choose download preferences.
4. Type a title and press Enter or select the magnifying glass. **All** includes movies and TV series. Use the language chip to change the saved languages. With one configured source SubLoader uses it automatically. With several, choose a source or leave **All sources** selected.
5. For discovery, leave the field empty and select **Browse popular on Cinemeta**. Filter by genre or year. Choose the [poster](POSTERS.md) matching the year and type. For a series, choose from the returned seasons and episodes. **Find another episode** requests a season or episode missing from the first results. **Settings → Providers → Show posters** switches between poster and direct search.
6. Download the desired release. Episodes go in `Series (Year)/Season 02/S02E03/`, with all languages together. Movies use `Movie (Year)/`. The catalog year is omitted when unavailable. Season packs split into episode folders when filenames identify a single episode in that season. Other entries stay at season level. Existing files are left in place.

SubSource uses one combined language request for each of up to four title matches and shows the first 100 results per title. See its [terms](https://subsource.net/terms) before using downloads. Local folder search reads filenames up to five directories deep and stops after 10,000 entries or 2,000 matches.

For each language and online media type, SubDL requests up to 30 results and OpenSubtitles requests up to five pages. All queries both types. The offline limit is 2,000 results per language. Groups reflect available matches. Change grouping in **Settings → General**. Select a language count to filter the results and select it again to clear the filter.

### From Search to bilingual subtitles

Follow the [search and export diagrams](docs/user-flows.md) or [try two German and Arabic sample files](docs/acceptance-tests.md) offline.

**Save 2 and review** appears when the filtered results contain a single matching pair for two languages and one movie or episode. The release names must agree on edition details including resolution, source and group. Both downloads use the same destination. A partial failure keeps the successful download and reports the failed language. Timing still needs a preview.

1. Choose **Save 2 and review** or select two matching releases yourself. For ZIP downloads, enable extraction first. For a season pack, select the two files for the same episode in **Downloads → Episode pairs**.
2. In **Editor**, check which file is locked. To keep Arabic timing and adjust the German subtitles, use German as the editable track on the left and Arabic as the reference on the right. **Swap tracks** exchanges the roles.
3. [Match the lines](docs/user-flows.md#combine-two-tracks), preview **Smart Sync**, then choose **Apply Sync** or **Discard**. Review the beginning, middle and end against your video.
4. Press **Ctrl+S** and select **Include the reference as bilingual subtitles**. Choose a format and **Save a copy…**. To save only the editable subtitles, leave the box clear.

For opposite-edge ASS layouts, browser review or comparison of saved versions, use **More → Advanced file comparison and export…**. This dialog reads [saved files](docs/user-flows.md#timing-and-placement). Save an edited SRT copy first to include changes.

## Saved subtitles

Open **Library** with Ctrl+2. Browse your downloads by movie or series, add existing folders and select a season and episode. **Edit** opens an SRT at its first cue. **Resume** reopens the most recent Library edit at the last cue. If a matching second language is available, check the read-only dialogue alongside your edits or choose **Review pair** to open both tracks in Dual.

Press Ctrl+F to find a cue and Ctrl+S to open **Export**. The editor leaves the original intact. See [browsing and editing](docs/user-flows.md#reopen-a-saved-episode) for matching, recovery and local storage.

## Offline library

Use a compatible FTS5 metadata index and a matching SQLite subtitle archive. See [opensubs-db-search](https://github.com/Lowitle/opensubs-db-search) for upstream setup instructions.

**Settings → Offline search** supports manual selection, folder scanning for compatible schemas and direct HTTPS database downloads. Downloads require a trusted SQLite URL and independently obtained SHA-256 checksum. Files are streamed to disk, checked for integrity and compatible schema, and published without overwriting existing files. The destination filesystem must support hard links.

Databases are accessed read-only. Downloads are limited to 256 GiB. Database files are not bundled; a predefined download catalogue, torrent handling and raw TSV index generation are not included.

## Smart Sync on dev

Keep one subtitle track on time and adjust the other without rewriting its dialogue. Use **Dual → Smart Sync** in the desktop editor or **Sync before playback** in the extension. [Smart Sync](docs/smart-sync.md) checks timing, then a small Arabic, German and English dictionary. The editor aligns groups of consecutive cues offline and keeps the original wording. [See the review window](docs/smart-sync.md#review-offline-matches). Local Qwen3 is optional and off by default.

## Browser subtitles on dev

Play a bilingual export or two local subtitle files in Edge or Chrome. Choose **Extensions → Save browser extension ZIP…** and follow the [installation guide](docs/browser.md). Only use trusted pages because the player can read added captions.

## Extensions and offline translation

Extensions can be discovered locally or installed from a ZIP file or HTTPS URL with an independently verified SHA-256 checksum. Packages are limited to 256 entries and 2 GiB compressed/expanded.

**Editor → Translate → Ollama** offers direct local translation between English, German, Arabic, French, Spanish, Italian, Portuguese and Polish. Install [Ollama for Windows](https://ollama.com/download/windows) separately. Use **Check installed** or download the models you want. SubLoader does not bundle model weights.

- [TranslateGemma 4B](https://ollama.com/library/translategemma:4b) translates subtitles.
- [Qwen3 Embedding 0.6B](https://ollama.com/library/qwen3-embedding:0.6b) compares dialogue across languages for **Smart Sync**. No translated reference is required.

See [local model setup and limits](docs/user-flows.md#local-models). These features are experimental pending real-model acceptance testing.

**Editor → Translate → Extension worker** supports English → Arabic and German → English → Arabic through a compatible external protocol-v1 worker. One worker process is retained for each subtitle job. Translation is batched, supports cancellation, preserves timestamps and can export bilingual SRT files.

Workers run with your user permissions. A separate process is not a security sandbox, and checksum verification alone does not authenticate a publisher. Only install and execute trusted packages. See [extension protocol source](src/extension_protocol.rs) for the interface.

## Privacy and storage

- No telemetry, mandatory account or permanent background service.
- Online requests are made when online features are used.
- Preferences in `%APPDATA%/SubLoader/settings.json` include Library folders, selected title matches, edited copy paths and the last Library cue. Use **Library → Manage folders → Forget Library activity** to remove matches and editing history.
- Manual matches are stored in `cue-matches.sqlite3` beside settings. They are keyed to the contents of the track pair. The database stores cue numbers and fingerprints without dialogue or filenames.
- Existing SubHunter-RS preferences are migrated if the new settings file does not exist.
- API keys are stored in Windows Credential Manager, not plaintext settings.
- Extensions: `%APPDATA%/SubLoader/extensions/`.
- In **Settings → About**, choose **Stable** for published releases or **Development** for prereleases and Windows test builds. **Automatic updates** checks immediately, at launch and every six hours while open. SubLoader downloads and verifies the installer, gives you 30 seconds to postpone, then upgrades and reopens. For notifications alone, use **Check GitHub at startup**. Both options default to off. See [update options and verification](docs/update-distribution.md).

## Limits and compatibility

Subtitle processing inputs are limited to 4 MiB. SRT tools support up to 50,000 cues and 64 KiB per cue, with additional bounded processing and output limits. Translation accepts up to 5,000 cues of 4,096 bytes each. Cancellation is cooperative and may be delayed by blocking network reads. Forced termination can leave partial files.

Windows visual behavior, live provider downloads, credential persistence and database/extension integration require manual acceptance testing. OpenSubtitles account login and video hash matching are not included.

## Build from source

Install stable Rust, the Windows MSVC build tools and the Windows SDK. The SDK resource compiler embeds the [multi-size application icon](assets/app/SubLoader.ico) in the executable. The installed app needs no separate icon files.

```sh
cargo check --all-targets
cargo test
cargo run
cargo build --release
```

The optimized executable is `target/release/subloader.exe`. [Windows CI](.github/workflows/ci.yml) checks ordinary pushes and runs Rust tests. Pull requests to main add policy and dependency checks. Request an installer with the manual executable option or `[test-exe]` in the head commit message. The [release workflow](.github/workflows/release.yml) publishes the approved files from a successful main run after a matching tag is created. The [distribution checklist](docs/update-distribution.md) explains the required review record. To build the installer locally, install [Inno Setup 6](https://jrsoftware.org/isinfo.php), run `cargo build --release`, then run `./installer/build.ps1` in PowerShell. Installer output is placed in `dist/`.

See the [Windows acceptance checklist](docs/windows-acceptance.md) and [v1.0.0 release notes](docs/release-v1.0.0.md).

## Roadmap

The [project roadmap](docs/roadmap.md) tracks planned work and acceptance tests. The [UI roadmap](docs/ui-redesign-roadmap.md) covers navigation, accessibility and performance.

| Target | Focus |
| --- | --- |
| 1.0.0 | Windows release candidate under feature freeze, pending testing and security review |
| 1.0.1 | Subtitle download history, cancellation and retry |
| 1.0.2 | Automatic bilingual pairing and smarter synchronization |
| 1.0.3 | Additional subtitle providers and quality ranking |
| 1.1.x | Local translation, downloadable models and multilingual dialogue matching |
| 1.2.0 | [Browser subtitles](docs/browser.md) on dev, Windows verification pending |
| 1.3.0 | [Popular movies and series, genre filters and title details](POSTERS.md) on dev |

## License and credits

GPL-3.0-only. Inspired by [SubHunter](https://github.com/Hyzokaaa/SubHunter) by Hyzokaaa. SubLoader is a native Rust reimplementation, not a complete port. Built with egui/eframe, fluent-egui, reqwest, rusqlite, encoding_rs and other open-source Rust libraries.


The Arabic preview uses cosmic-text and the bundled Noto Sans Arabic font. See the [SIL Open Font License](assets/fonts/OFL-NotoSansArabic.txt).

[Microsoft Fluent System Icons](assets/fluent/README.md) are distributed under the [MIT license](assets/fluent/LICENSE.txt).
