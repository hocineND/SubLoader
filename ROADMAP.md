# SubLoader roadmap

[Change history](CHANGELOG.md) covers v0.7.0 through v0.8.1. Future version assignments are proposals. No dates are promised.

| Milestone | Scope | What would demonstrate readiness |
| --- | --- | --- |
| v0.8.2 | Arabic display, bilingual timing tolerance and player compatibility | Verify joined glyphs and editing on Windows, compare exact and tolerant merges, document playback per format and player |
| v0.8.3 | Editor undo, bulk edits and timeline navigation | Undo restores text and timestamps, cancellation leaves the input intact, large edits remain responsive |
| v0.9.0 | Optional extensions and local English/German → Arabic translation | Test offline after model setup, handle missing models and worker failure, keep the base app independent |
| v1.0.0 | Stability, accessibility, touch and resource use | Repeat the acceptance suite and record measured performance on named Windows hardware |

Media discovery is deferred. A browser extension would be a separate project. Follow the [release process](docs/release-process.md) for each milestone.
