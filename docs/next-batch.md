# SubLoader — Next development batch

**Date:** 2026-12-28
**Target:** dev branch, one coordinated batch after approval
**Status:** Planning only. No application code changes in this planning step.

## 1. Smart Sync: fix the timing foundation

Observed in the Dune German-to-German screen: 1,013 rows, 920 requiring review, 93 unmatched, 838 starts within 500 ms, speed factor 1.0427181 and offset +1,030.3 ms. Only 11 changes were selected. Another German/Arabic attempt reportedly returned 953 review items. These are symptoms to reproduce, not a measured accuracy benchmark. The speed factor is consistent with a possible 25/23.976 fps conversion, but does not establish the actual source frame rates.

The suspected cascade is caused by mixing proposed, transformed time coordinates with original timestamps for rejected or unresolved rows. Boundary checks can then flag otherwise correct neighboring matches. Verify this against the exact subtitle pair before declaring it the sole cause.

- Estimate a robust global timing transform (offset and speed), followed by piecewise adjustments only where anchors support a discontinuity or different edit.
- Establish one consistent tentative timing baseline throughout each reliably fitted segment before evaluating local cue matches. Keep unsupported regions explicitly unresolved.
- Separate timing correction, textual matching, segmentation and validation. A valid global timing correction must not be discarded simply because an individual sentence remains unmatched.
- Compare both start and end times. Analyze overlap in the same time coordinate system; do not generate cascading false alarms or arbitrarily shorten cues.
- Retain intentional original overlaps (such as simultaneously positioned ASS speakers), and distinguish them from newly introduced invalid overlaps.
- For a confidently matched 1:1 cue, copy both reference timestamps exactly onto the editable cue. Respect locked reference data and manual anchors.
- Report offset, speed, local discontinuities, match confidence, genuine timing conflicts and unresolved text groups separately.
- Keep a reversible preview and single undoable application of the sync operation.

## 2. Alignment engine: offline first

- Detect the language of each track from provider metadata and text, with manual override.
- Same-language matching: exact normalized text, token similarity, punctuation-insensitive matching, fuzzy edit distance and contextual sequence matching.
- Cross-language matching: timing overlap after correction, bilingual dictionary evidence, names, numbers, cognates, relative position and neighboring anchors. German/Arabic scripts and language-specific punctuation require appropriate normalization.
- Normalize a comparison copy only. Preserve original subtitle text, markup, line breaks, speaker labels, colors and position in the working source.
- Use ordered sequence alignment, with bounded local search and manual anchors, to support 1:1, 1:N, N:1, N:M and unmatched groups on either side. Avoid treating cue number as correspondence.
- Keep short/repeated lines ambiguous unless surrounding evidence resolves them. Use confidence and margin checks; do not force a translation match merely from timing.
- Recalculate the local interval between trusted anchors when a user corrects a correspondence.
- No mandatory AI, cloud service or translation API. Optional multilingual embeddings may be explored separately if deterministic methods prove insufficient.

## 3. SDH-aware matching

Add an independently configurable checkbox to each track, near its language and role:

    [x] SDH / CC       [ ] SDH / CC
    Editable (DE)      Reference (AR, locked)

Automatic detection should use download metadata, known tags and content clues. User overrides take precedence and persist in library metadata. SDH is a subtitle accessibility characteristic, not a file format.

- Recognize sound effects, music, nonverbal vocalizations, language announcements, speaker names and dialogue mixed with accessibility descriptions.
- Handle bracketed and unbracketed Arabic descriptions, German and English conventions, italics, and color or position markup. Avoid interpreting ordinary dialogue as an SDH description just because it is capitalized, bracketed or colored.
- Skip non-dialogue when the purpose is dialogue alignment. Preserve it in the source and leave an empty opposing cell where no counterpart exists.
- For mixed cues, compare the dialogue portion while retaining its SDH portion and formatting.
- Provide an SDH tool for inspect, clean, retain and transfer operations. Transfers should be direction-aware, confidence-scored, reversible and reviewed when uncertain. Do not copy source-language dialogue as if it were a translation.
- Transfer supported speaker colors, positions, styles, and reviewed accessibility descriptions to the corresponding target dialogue. Use actual matched groups for transfer, especially across segmentation differences.
- Export ASS when richer positioning and speaker styling must survive. Warn that SRT color/position extensions are not consistently supported by players; avoid silently losing formatting.

## 4. Dual editor: grouped visual alignment

- Retain the unified editor: empty view with drag/drop and Open, single subtitle view with one track, second subtitle drop automatically enables Dual.
- Toolbar below the subtitle grid, above the timeline. Dual settings appear only in dual mode. Timing, Encoding, Format, Validate, Translate, SDH and other file utilities live in the same editor.
- Dual grid: editable start/end, editable text, reference text, reference start/end. Vertically align corresponding translations and groups. Leave gaps where content is missing or SDH exists on only one side.
- Timeline retains two synchronized tracks, containing the actual cue intervals rather than fabricated one-to-one blocks.
- Manual links: drag from one cue to another; Ctrl-click consecutive cues and drag to form many-to-one or one-to-many links. Support multiple arrows converging to or branching from one cue, plus many-to-many groups.
- Place links in the center of the grid and provide equivalent timeline selection. Confirm the selected group with Enter in match mode, Esc cancels and Ctrl+Z undoes. In text editing mode, Enter commits text and Shift+Enter inserts a newline. Keep these contexts distinct.
- For a true merge, use the group's first reference start and last reference end, preserving text ordering and meaningful line breaks. For a true split, use actual reference boundaries where they exist, otherwise explicitly preview an estimated/manual boundary.
- Keep reference file read-only by default and preserve stable cue and group identifiers so that text edits do not unexpectedly erase matches.
- Validation and Smart Sync review use the right-side preview area as a nonmodal, scrollable panel with filters and jump-to-cue actions rather than an obstructive dialog.
- Translate can reuse the same dual alignment, timing, manual anchors, segmentation and review infrastructure.

### New: visually split reference text without changing its time

Allow a user to place a caret in a reference cue or select two lines and choose **Split text only**. In the reference column, the resulting fragments become individually selectable match targets, but continue to share the original cue's ID and exact start/end interval.

Example (illustrative dialogue):

| Editable cue | Reference fragment | Reference time |
| --- | --- | --- |
| Bist du bereit? | Are you ready? | 00:10.000–00:13.000 (shared) |
| Dann los! | Let's go! | Same original interval |

- Display one vertically spanning timestamp cell or a shared-time bracket across the fragments. Do not fabricate extra timestamps in the reference timeline.
- Store fragments as logical views of the original text, with stable text ranges and a shared parent ID. The original source file, reference timing, text and formatting remain unchanged.
- Allow split, undo split, group and match operations on these logical fragments even while the reference is locked. No write permission on the reference file is implied.
- Manual arrows may link the separate fragments to different editable cues, or link the whole group. Apply the same alignment mechanism whether the longer cue is on the editable or reference side.
- If the editable side has multiple sequential cues, the group can have exactly the reference start and end. Do not duplicate the full reference interval onto every editable cue. Retain appropriate internal boundaries, map them proportionally when reliable, or allow an explicit user-defined boundary. Mark uncertain internal boundaries as estimates. No automatic claim of independently known timestamps.
- If the editable side is merged into one real cue, its start and end can equal the full original reference interval exactly.
- The reference remains a single timed cue in the playback timeline and is not changed on disk. A physical split with separate times is a distinct, explicit operation on an editable copy.

### New: contextual Review mode, direct correction and SDH classification

- When Smart Sync needs human input, mark the actual affected cue or group in the dual grid and both timeline tracks. Use amber review indicators, a short reason, and clickable link arrows. Clicking a review icon or arrow selects the group, jumps to its time, and opens the Review toolbar in the existing toolbar area below the grid. No separate blocking modal.
- Show a Review button with the outstanding group count. Provide Previous/Next unresolved group arrows, filters for uncertain match, split/merge, missing cue, timing conflict and SDH, and a visible progress count. Keep the preview or right-hand review details available; show original, reference and proposed values with the reason for intervention.
- Contextual actions: Accept suggested match/timing; Reject suggestion (retain existing editable content and remove the proposed link, allowing rematching); Match manually (drag arrows or Ctrl-click); Split (real editable cue or reference text-only when appropriate); Merge selected editable cues; edit timing/text; Skip for now.
- Add a classification control for dialogue, sound effect/noise, music/background score, song lyrics, speaker label, other SDH, and on-screen text/credit. Allow a user to select only the relevant fragment inside a mixed cue. Classification is separate from deletion: it informs matching, SDH transfer and optional cleaning. Lyrics are not automatically discarded or treated as non-dialogue if the other track translates them.
- Use manual classifications and matches as trusted evidence for local realignment. A confirmed music or sound-only cue with no translation can be intentionally unmatched, so it no longer calls for a dialogue match. Distinguish intentionally unmatched, rejected suggestion, deferred and genuinely unresolved states.
- Accepting or resolving a group updates the grid, arrows, timeline, preview and review count immediately; optionally advance to the next unresolved group. Keep actions undoable and preserve reference locking. Avoid silently applying uncertain transformations to neighboring cues.
- Support keyboard review navigation and shortcuts without interfering with text editing. Offer bulk accept only for selected or clearly high-confidence proposals, with a reversible preview.
- Acceptance test: clicking a flagged group opens the contextual actions in place, split/merge and manual arrow matching work without leaving review, marking a sound/music cue intentionally unmatched resolves its review item without removing text, rejected suggestions do not overwrite the source, and undo restores the prior state and review count.

## 5. Library poster cache and metadata

- Cache artwork persistently on disk by verified title ID (IMDb or equivalent) with an appropriate fallback identity. Reuse poster/backdrop across seasons, episodes, subtitle languages and repeated visits.
- Fetch missing artwork once, provide intentional refresh and cache-clear actions, track disk usage and handle unavailable/invalid artwork gracefully. Display cached art after restart and when network access is disabled.
- Preserve download metadata before ZIP extraction, and associate it with the extracted subtitle entries. Capture title IDs, movie/series, year, season/episode, language, release, provider, SDH/CC, archive/entry identity, format, and known release compatibility information.
- Filename parsing is fallback evidence, not the primary source of identity. Use structured provider metadata and NFO when available. Preserve unknown or conflicting values for review instead of inventing metadata.
- Group library entries by verified movie/series identity and organize episodes, languages and release variants within it.
- Show a best-match recommendation in search results before download, using known media release, FPS, cut, source (BluRay/WEB), language, accessibility preference and other available release information. Explain match factors and uncertainty. Audio tags such as DDP5.1 are useful release clues but do not by themselves establish subtitle timing compatibility.

## 6. Acceptance tests before shipping

- Same-language: identical content with formatting/punctuation differences, near-identical German versions, paraphrases, short repeated lines and changed cue boundaries.
- Different languages: German/Arabic and English/Arabic with known anchors, multiple segmentation patterns, missing lines and unmatched introductions/credits.
- SDH: standard-to-SDH and SDH-to-standard, mixed cues, Arabic descriptions with and without brackets, speaker styles and overlapping positioned captions. Original content preserved unless an explicit edit is approved.
- Timing: constant offset, speed difference, local cuts, simultaneous captions, incorrect outlier anchors, unmatched stretches and exact copying of start/end for confident 1:1 matches. Verify baseline consistency and no artificially created overlaps.
- Reference text-only split: shared parent and interval, distinct arrow targets, original timeline block unchanged, export never modifies locked source, undo restores original view and matching state. Validate grouped target timing without duplicated full-interval overlaps.
- Manual matches: 1:N, N:1, N:M, undo, local recalculation, preserved manual anchors, save/reopen and correct reference locking.
- UI: empty/single/dual states, automatic second-file activation, conditional toolbar, RTL display, scrollable right-side review, narrow window and keyboard interactions.
- Library: repeated visits/restart/offline artwork availability, shared poster across entries, refresh/clear, ZIP/NFO metadata recovery and best-match explanations.
- Measure confirmed correspondence accuracy, timing residuals (both boundaries), unnecessary review count, missed matches, real conflicts and time taken compared with the current version. Do not use a low review count alone as a success metric.
- Test with real user-provided examples where available and independent synthetic fixtures. The screenshot's exact German pair should be identified before claiming that particular regression is fixed.
- Build and run the Windows dev artifact, then provide a test summary and known limitations. No release promotion without validation.

## 7. Research references

These establish useful approaches, not a guarantee of matching every subtitle pair.

- [ffsubsync — how it works](https://ffsubsync.readthedocs.io/en/latest/how_it_works.html): speech/activity timing signals, global offset and frame-rate considerations.
- [ALASS core (Rust)](https://docs.rs/alass-core/latest/alass_core/): subtitle interval alignment with timing discontinuities; does not determine text split semantics.
- [Subtitle Edit — point sync](https://github.com/SubtitleEdit/subtitleedit/blob/main/docs/features/point-sync.md): manual synchronization anchors.
- [Subtitle Edit — remove hearing-impaired text](https://subtitleedit.github.io/subtitleedit/features/remove-text-hi.html): accessibility-text handling.
- [Tiedemann — Improved Sentence Alignment for Movie Subtitles](https://www.clinjournal.org/CLIN_proceedings/XVII/tiedemann.pdf): timing overlap and sentence alignment on subtitle data.
- [Vecalign](https://aclanthology.org/D19-1136/): multilingual embedding-based sentence alignment; optional future approach, not required for offline-first matching.
- [Bertalign](https://github.com/bfsujason/bertalign): anchor-based and grouped sentence alignment; language support and performance must be independently tested for German/Arabic.

## Implementation boundary

This document records the desired behavior and proposed interpretation of reference text-only splitting. No source code, repository branch, or application build was modified while preparing it. The exact internal timing of fragments is unknown unless separately established.
