# Windows acceptance tests — v0.9.0

Record the executable commit, Windows version, display scaling and results. Do not mark tests passed without observing them. Use a disposable destination and trusted sample databases/packages. Never paste credentials into screenshots or logs.

- [ ] Launch standalone executable on Windows; close and reopen.
- [ ] Install as a standard user without administrator access; verify Start menu and optional desktop shortcuts, launch and version.
- [ ] Upgrade over the same installation, then uninstall; confirm preferences, credentials, databases, extensions and downloaded subtitles remain untouched.
- [ ] Verify both executable hashes and review antivirus assessment for exact release artifacts.
- [ ] Record reviewed security and acceptance clearance in docs/release-clearance-v0.9.0.md before creating the release tag.
- [ ] Check System, Light, Dark and optional Mica Alt (solid fallback).
- [ ] Resize from minimum to maximized; toggle sidebar; confirm controls remain visible.
- [ ] Search a movie and a series in DE/EN/AR; test Tree, Compact, Cards, Grid, filters and title alignment.
- [ ] Test live SubDL and OpenSubtitles search/download with personal credentials; confirm provider warnings and pagination.
- [ ] Confirm language and layout preferences persist, credentials persist securely.
- [ ] Scan a folder for known compatible index/archive files; search and extract a subtitle offline.
- [ ] Download a small trusted compatible SQLite fixture using its verified SHA-256; check success, bad checksum, wrong schema, cancellation and existing destination protection.
- [ ] Import a trusted protocol-v1 test worker ZIP locally and from HTTPS; test bad checksum, cancellation, handshake, removal.
- [ ] Test translation protocol with a compatible trusted test worker if available. Real neural translation is deferred, not a release claim.
- [ ] Test subtitle tools, export and unsaved editor close confirmation.
- [ ] Check memory and responsiveness during network/file jobs.
- [ ] Confirm all CI checks pass for exact release candidate commit.
- [ ] After acceptance, merge candidate into main and create tag v0.9.0 at merged commit to trigger release.

A test worker is not evidence of neural translation quality. Do not publish a release claiming bundled AI models.
- [ ] Verify secondary Settings navigation has no separate background or separator in all themes and Mica states; verify collapsed primary navigation has no idle button boxes, and keyboard focus is visible.
- [ ] Check accessible names and keyboard navigation with Windows Narrator; test contrast and scaling against docs/ui-design-system.md.
