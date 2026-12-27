# SubLoader roadmap

[Change history](CHANGELOG.md) covers v0.7.0 through v0.8.1. Future version assignments are proposals. No dates are promised.

| Milestone | Scope | What would demonstrate readiness |
| --- | --- | --- |
| v0.8.2 | Arabic display, bilingual timing tolerance and player compatibility | Verify joined glyphs and editing on Windows, compare exact and tolerant merges, document playback per format and player |
| v0.8.3 | Editor undo, bulk edits and timeline navigation | Undo restores text and timestamps, cancellation leaves the input intact, large edits remain responsive |
| v0.8.4 | Separate ASS positions, track styles and merge diagnostics | Swap top and bottom without retiming. Preserve multiline text and account for every input cue |
| v0.8.5 | Saved language profiles and optional offset suggestions | Preview before and after, reject weak matches, restore exact timing and keep unmatched lines |
| v0.9.0 | Optional extensions and local English/German → Arabic translation | Test offline after model setup, handle missing models and worker failure, keep the base app independent |
| v1.0.0 | Stability, accessibility, touch and resource use | Repeat the acceptance suite and record measured performance on named Windows hardware |

## v0.9 candidate review priority

Before promoting the v0.9 candidate, address [movie and series search and Tools layout](docs/movie-and-series-search.md). Verify film searches independently of TV results, preserve real specials, prevent false S00 folders and surface conflicting episode metadata. Check that results and the save destination agree.

## Bilingual subtitles

Based on the [Bazarr+ audit](docs/audits/bazarr-plus.md). These additions are proposed, with [acceptance checks](docs/acceptance-tests.md) for each stage.

1. **v0.8.2 — Playback baseline.** Verify PR #5 on Windows. Compare raw SRT, WebVTT and ASS with actual playback. Record whether each player accepts the format, keeps line breaks and renders Arabic correctly.
2. **v0.8.4 — Placement.** Retain per-track text and timing until export. Offer stacked lines or distinct ASS events with independent position, font, size, color and outline. Show unmatched and ambiguous cues before saving.
3. **v0.8.5 — Repeatable setup.** Save a German/Arabic preset with timing reference, line order, output format, styling and tolerance. Show the evidence for any suggested timing shift and require confirmation.
4. **Backlog — Batch and third language.** Pair by episode and release, flag forced-only tracks, exclude generated outputs and report skips. Consider three languages after two-track readability and performance pass.

Media discovery is deferred. A browser extension would be a separate project. Follow the [release process](docs/release-process.md) for each milestone.
