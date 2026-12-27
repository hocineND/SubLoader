# Working on SubLoader

Read [progress](PROGRESS.md) and the [architecture](ARCHITECTURE.md) before touching the affected workflow. Check the target branch and distinguish proposed behavior from main.

- Keep work on a focused branch. Describe the user-visible outcome, regressions checked and remaining Windows checks in the PR.
- Use synthetic subtitles. Redact personal paths, API keys, tokens and provider responses from logs and screenshots.
- Preserve offline use and original files. Keep expensive processing off the UI thread.
- Update the navigation map and interaction reference when controls change. Link defect IDs to reproducible checks.
- For Rust changes run cargo check --all-targets and cargo test where supported. Record skipped checks honestly. For documentation check links and compare claims against the source revision.
- Leave merging, tagging and publishing to explicit maintainer direction.
