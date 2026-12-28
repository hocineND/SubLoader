# Windows acceptance tests — v1.0.0

Record the executable commit, Windows version, display scaling and results. Do not mark tests passed without observing them. Use a disposable destination and trusted sample databases/packages. Never paste credentials into screenshots or logs.

- [ ] At 100%, 150% and 200% scaling, check the blue arrow and two subtitle lines in Explorer, the title bar, Alt+Tab, the taskbar and Settings → About. Launch the installed app to check that no separate icon files are needed.
- [ ] Verify the same icon on the setup executable, Start menu entry, optional desktop shortcut and Installed apps entry.
- [ ] Launch standalone executable on Windows; close and reopen.
- [ ] Install as a standard user without administrator access; verify Start menu and optional desktop shortcuts, launch and version.
- [ ] Upgrade over the same installation, then uninstall; confirm preferences, credentials, databases, extensions and downloaded subtitles remain untouched.
- [ ] Verify installed and installer executable hashes and review antivirus assessment for exact release artifacts.
- [ ] In Settings → About, verify a legacy-only feed offers no download. Check channel changes and newer approved Stable and Development releases with an older client.
- [ ] In Development, check two Windows packages with the same version and different commits. The earlier package should offer **Download update** for the later successful `dev` run without GitHub login. The later one should suppress its own alert. Check an expired artifact and a failed run. A package missing its GitHub digest must never offer installation. Inspect the anonymous download step separately from the overall CI result.
- [ ] Verify a fresh install and an older profile with startup checks off make no update requests. An older profile with **Check GitHub at startup** enabled should check once and never start downloading on its own. **Review** opens About. **Dismiss** leaves work intact.
- [ ] On the earlier of two installed Windows builds, enable **Automatic updates** in Development. Check for immediate detection and verified download without a GitHub account. Repeat on launch and after six hours while open. Switching channels must disable automatic updates and clear the previous offer.
- [ ] Check that cancellation, a failed download or a changed installer cannot start Setup. Verify that pending work, unsaved edits, a subtitle preview and loss of focus each prevent automatic installation.
- [ ] Select **Later** during the 30-second countdown. Confirm there is no automatic restart for the rest of the session. On a subsequent launch, let the countdown expire. Repeat with **Install now**. Verify the app reopens once, reports the new commit and retains its settings. Check that Windows security prompts are respected.
- [ ] Download the installer, compare its hash with the reviewed manifest and check the Windows Internet zone. Cancel confirmation and verify SubLoader stays open. Confirm installation, finish Setup and verify the restarted app reports the new commit.
- [ ] Check cancellation, closing during a transfer with unsaved edits, an interrupted connection, a wrong digest and an existing destination. No partial executable or overwritten file should result.
- [ ] Check System, Light, Dark and optional Mica Alt (solid fallback).
- [ ] Resize from minimum to maximized; toggle sidebar; confirm controls remain visible.
- [ ] Search the same title as Movies and TV series in German, English and Arabic. Check poster and list views, filters, adaptive result rows and optional episode grouping. Confirm film folders have no S00 suffix.
- [ ] Select an episode, then a different season. Check the episode resets. Use **Find another episode** to request a missing episode and clear the request to return to the whole series.
- [ ] Try a movie with a unique matched release in German and Arabic. **Save 2 and review** should ask for one destination. Verify the two saved SRTs are opened in the same editor in Dual mode. Test an error on one download and confirm an earlier SRT is never substituted. Check that ambiguous releases have only single-file actions.
- [ ] Run the [German and Arabic sample check](acceptance-tests.md) with 0 and 200 ms tolerance. Check the preview and exported SRT, WebVTT and ASS in compatible players. Check right-to-left text, punctuation, timing and both separate and reversed ASS positions.
- [ ] On builds with the [full-file timing review](acceptance-tests.md#check-a-longer-pair), try the late gap and 2.5-second delay. Check **Preview shift**, **Undo shift** and full export with **One track only** active. At narrow widths, verify the page controls and Arabic text are fully visible with Touch controls.
- [ ] Test live SubDL and OpenSubtitles search/download with personal credentials; confirm provider warnings and pagination.
- [ ] Confirm language and layout preferences persist, credentials persist securely.
- [ ] Scan a folder for known compatible index/archive files; search and extract a subtitle offline.
- [ ] Download a small trusted compatible SQLite fixture using its verified SHA-256; check success, bad checksum, wrong schema, cancellation and existing destination protection.
- [ ] Import a trusted protocol-v1 test worker ZIP locally and from HTTPS; test bad checksum, cancellation, handshake, removal.
- [ ] Test translation protocol with a compatible trusted test worker if available. Test the Ollama route separately as described below.
- [ ] Open the [editor](editor-buttons.md) with Ctrl+3. Edit a cue, check **Undo** and **Redo**, then press Ctrl+S and verify **Export → Save a copy…** preserves the original. Make another edit and check the unsaved changes prompt on close.
- [ ] Start in an empty editor. Drop a subtitle, edit the first cue, then drop another subtitle. Confirm the editor stays open, Dual activates and the first edit and playhead survive. Toggle Dual twice and check the same reference. Try two simultaneous drops, a duplicate, a malformed file and a third track.
- [ ] Check **Timing**, **Encoding**, **Format** and **Validate** below the grid. Choose **Translate → Check first cue**. Confirm edits appear before approval. In Dual, review translation-assisted timing, apply and undo. Verify both original texts.
- [ ] Look up a Library title with many poster results. Check scrolling to the last result on a short window and the full-height poster gallery on a wide one.
- [ ] Check memory and responsiveness during network/file jobs.
- [ ] Confirm all CI checks pass for exact release candidate commit.
- [ ] Follow the [distribution checklist](update-distribution.md). Review the exact main CI files and record their source, run and manifest hash in a later clearance commit on main. Only after approval, tag the original reviewed source commit.

A test worker is not evidence of neural translation quality. Do not publish a release claiming bundled AI models.
- [ ] Verify secondary Settings navigation has no separate background or separator in all themes and Mica states; verify collapsed primary navigation has no idle button boxes, and keyboard focus is visible.
- [ ] Check accessible names and keyboard navigation with Windows Narrator; test contrast and scaling against docs/ui-design-system.md.

The dev CI setup check installs the locally built package, replaces a placeholder in the original folder, checks that update mode starts the app once and verifies uninstall on a disposable runner. Interactive Windows prompts, credentials and upgrades between different builds still need manual testing.

## Video matching on dev

- [ ] Drag a single MKV from Explorer onto Search. Repeat with Ctrl+O. Check title, type, year, keyboard focus and the layout at minimum width. Confirm that no provider request runs before submission.
- [ ] Use a local subtitle folder containing DE and AR files for both `North.2024.1080p.WEB-DL-Atlas` and `North.2024.Extended.1080p.WEB-DL-Atlas`. Add language suffixes such as `.de.srt`. Drop each corresponding video in turn. Only the matching cut should appear in **Review pair**.
- [ ] Test an episode, a special, an ambiguous pair, a wrong year and a different release group. Edit the detected title and verify manual selection remains available. Check that filtering never promotes an unrelated pair.
- [ ] With an online provider, verify a two-track download, a partial failure, a pack and a conflicting extracted filename. Only two distinct matching SRTs qualify for automatic alignment.
- [ ] Repeat the [longer pair check](acceptance-tests.md#check-a-longer-pair) with a matched release. Check the automatic preview and Undo, confirm weak evidence keeps the baseline, and verify both source files remain unchanged.

## Local neural models on dev

- [ ] Start without Ollama. Check the missing-service message and confirm manual review and extensions still work.
- [ ] Start local Ollama, download each model, interrupt a download and retry. Restart the app and check the installed list.
- [ ] Disconnect from the internet. Translate the German sample into Arabic and check meaning, joined letters, punctuation and timestamps. Repeat with bilingual output and reverse languages.
- [ ] Run `cargo test --locked --bin subloader neural::installed_local_models -- --ignored` with both models installed. This uses synthetic dialogue and makes no download requests.
- [ ] Compare multiple German and Arabic releases, including wrong episodes, an inserted scene, repeated replies and missing lines. Check ranking, undo, memory use, cancellation and exports. Record model digests and observed accuracy.
- [ ] Check the same exports with RTL punctuation protection enabled and disabled in two Windows players.
