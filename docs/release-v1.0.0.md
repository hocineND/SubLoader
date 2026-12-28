# SubLoader v1.0.0

First stable-core milestone: native Rust Windows subtitle downloader and toolbox. Optional neural engine and model distribution are deferred to a future version.

- Responsive Fluent-inspired interface, optional Mica Alt, four result views including default season/episode Tree.
- Multi-language search, OpenSubtitles pagination and expanded offline results.
- Subtitle editing, format conversion, synchronization, validation, cleaning and bilingual merge.
- Local database schema detection and direct HTTPS database downloads with independently supplied SHA-256.
- Local and remote extension ZIP installation with checksum verification.
- Persistent external translation worker protocol and bilingual SRT export. A compatible trusted external engine is required; neural runtime and models are not bundled or provided by this release.

Choose the portable EXE or the optional per-user Windows installer. Setup creates a Start menu shortcut and optionally a desktop shortcut; uninstall preserves user data and credentials. Both executables are unsigned. The release is held pending independent assessment of the reported Defender detection and manual acceptance; do not bypass security warnings. No Python, Electron or WebView2 required by the core. Database files and provider credentials are not included. Search coverage is bounded; provider availability and live downloads depend on service limits. This is the first stable-core release candidate until security and acceptance clearance is recorded. Verify the SHA256SUMS.txt checksum before running.