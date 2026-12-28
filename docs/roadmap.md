# SubLoader roadmap

Version numbers below are planning targets. See [published releases](https://github.com/hocineND/SubLoader/releases) for available downloads.

## Next three batches after 1.3

These batches group the remaining work by user task. Assign release numbers when the features are ready. The Windows and security checks below still apply.

| Batch | Scope | Acceptance check |
| --- | --- | --- |
| 1 · [Match a video](user-flows.md#match-a-video) | Implemented on dev. Identify one movie or episode by filename, suggest a unique pair and preview timing corrections. | Offline two-cut test passed. [Windows checks](windows-acceptance.md#video-matching-on-dev) remain open. |
| 2 · Automate a library | Download whole seasons and watch selected folders for new videos. Reuse the matching rules from batch 1. | Process a season twice, then add an episode. Download only missing subtitles, preserve existing files and flag uncertain matches. |
| 3 · Review and polish | Preview video with both tracks, edit timing on a visual timeline and refine layout, accessibility and performance. | Use the keyboard to correct a timing issue, preview Arabic and German together and export a new file without changing the originals. |

On `dev`, [automatic Windows updates](update-distribution.md) are opt-in. Test detection, verified download, postponement, installation and restart across two different builds before release.

## 1.0.0 — Windows release candidate

**Feature freeze for the release candidate.** Development of later 1.0.x features continues on `dev`. Limit this milestone to fixes, testing and release review. Keep the current feature set and runtime dependencies stable. The draft includes movie and TV search, optional poster lookup, the offline library, subtitle tools, the external translation worker interface, Windows setup and manual update downloads.

Before tagging, complete the [Windows acceptance checklist](windows-acceptance.md) and [accessibility review](ui-accessibility.md). Pay particular attention to these cases.

- Search for a title shared by a film and a TV series. Verify that a film saves without a season suffix and TV episodes keep their season and episode numbers.
- Preview a German and Arabic pair. Check joined Arabic letters, punctuation and reading order. Play stacked SRT and WebVTT files and separate ASS tracks in compatible players.
- Verify app icons, keyboard navigation, Narrator and touch controls at different Windows display scales.
- Exercise the installer, upgrade, uninstall and [manual update download](update-distribution.md) with the reviewed files.

[Windows run 11](https://github.com/hocineND/SubLoader/actions/runs/52219170259) passed anonymous download, installation, replacement and uninstall checks on the earlier `4d20a42` baseline. Repeat on the final candidate.

Publication remains on hold pending the [Defender investigation and security review](security-review.md). Record the CI run, source commit, checksums and clearance for the exact installer before tagging.

## 1.0.1 — Subtitle download history, cancellation and retry

**Downloads** keeps 500 local records. Retry jobs last for the current session. Cancellation stops between reads or before extraction.

- [x] Show the title, language, provider, status and destination. Let users open the folder or clear history without deleting subtitle files.
- [x] Allow cancellation during a subtitle download. Clean up incomplete files and keep completed files intact.
- [x] Retry a failed or cancelled download with its original selection. If the source has expired, offer a new search.

**Acceptance test.** Download a German subtitle, interrupt the Arabic download, then retry it. Verify the German file stays unchanged, exactly one complete Arabic file appears and both files can be selected for merging.

## 1.0.2 — Automatic bilingual pairing and smarter synchronization

On `dev`, [Save 2 and review](user-flows.md#combine-two-tracks) suggests a unique release match from filenames. **Dual subtitles** checks the downloaded files locally. The checked items below describe implementation on this branch. Windows playback verification remains open.

- [x] Align nearby cue boundaries, measure timing overlap across the whole file and let users browse intervals with only one track.
- [x] Preview and undo a consistent timing offset supported across the beginning, middle and end. Keep unmatched dialogue and original files intact.
- [x] Reverse separate ASS positions without changing the timing reference.
- [x] Match the chosen languages by title and edition. Use the movie year or the series season and episode when available. Handle downloads in any order and files extracted from season packs.
- [x] Warn when two local filenames identify different episodes and withhold shift suggestions for that pair.
- [x] Resolve ambiguous matches across season packs. Let the user pick a different pair or leave a file unmatched.
- [x] Distinguish gradual drift from an inserted scene and preview optional drift correction for bilingual pairs.
- [ ] Verify playback of multiline dialogue, unmatched cues and split lines in compatible players using the [German and Arabic samples](acceptance-tests.md) and [Bazarr+ edge cases](audits/bazarr-plus.md#reproduced-edge-cases).

**Acceptance test.** Shuffle German and Arabic files for two episodes, omit one translation and add a same-title film. Suggest only the complete episode pair. Preview the correction against known timestamps, then compare the export with the source files.

### Dialogue comparison and Semantic Sync

On `dev`, release evidence shortlists a pair before download. [Local comparison](user-flows.md#compare-bilingual-candidates) ranks up to eight downloaded candidates against a user-supplied translated SRT. Exact normalized dialogue supports split lines. An optional multilingual comparison now uses Qwen3 embeddings directly. Its thresholds still need calibration with actual subtitle releases.

- [x] Shortlist matching titles, episodes and editions before fetching candidates. Respect provider download limits and tell the user how many downloads the comparison will use.
- [x] Compare cues directly with a multilingual model or translate one track temporarily for comparison. Keep both original texts intact. Never send dialogue to an online translation service without consent.
- [x] Match consecutive groups in dialogue order. Combine meaning, neighbouring lines, time and duration. Allow one-to-many and many-to-one matches and leave gaps when dialogue is missing.
- [x] Estimate offset and drift from strong matches across the beginning, middle and end. Flag abrupt changes for review. Avoid stretching the whole track across a missing scene.
- [x] Explain the suggested pair using matched coverage, unresolved passages and timing differences. Let users preview, adjust or reject it. Offer translation of missing lines as a separate opt-in action.

**German–Arabic acceptance test.** Match “Warte hier. Ich hole den Schlüssel.” to two cues, “انتظر هنا.” and “سأحضر المفتاح.”, even with a timing offset. Include repeated “Ja” and “نعم” in different scenes, a missing line and a wrong episode with similar timestamps. The correct pair should rank first. Repeated replies alone must not anchor a shift. Leave the missing line visible and preserve the original Arabic wording in the export.

## 1.0.3 — More subtitle providers and quality ranking

Experimental [SubSource](https://subsource.net/api-docs) support uses a personal API key and local request counters. A user-selected folder also works offline. Verify authenticated search, download and rate limiting on Windows before release.

- [x] Add at least one provider after checking its access terms, credentials and rate limits. Show source-specific failures while retaining results from working providers.
- [x] Rank results by available evidence such as title ID, year, episode, language and release match. Explain each recommendation and flag conflicts.
- [x] Keep provider and language filters available and allow users to inspect lower-ranked candidates.

**Acceptance test.** Search for a film that shares its title with a series. Simulate one unavailable provider. Verify the matching film ranks above conflicting results, the reason is visible and a working source can still download the subtitle.

## 1.1.x — Local translation and multilingual matching

These items describe the implementation on `dev`. See [model setup](user-flows.md#local-models).

- [x] Download selected models through a separately installed local Ollama service. Show progress and allow cancellation.
- [x] Translate directly between the eight supported languages with TranslateGemma. Preserve cue times, preview output and support bilingual SRT.
- [x] Keep protocol-v1 extensions available and list locally installed workers.
- [x] Compare a pair or rank local candidates with Qwen3 Embedding. Require consistent timeline evidence before suggesting changes.
- [x] Support optional RTL punctuation protection for Dual subtitles and Translate exports.
- [ ] Verify on-device inference, cancellation, memory use and multilingual ranking with real models on Windows. Complete the [acceptance checklist](windows-acceptance.md) before release.

## 1.2.0 — Optional browser integration

- [x] Export the [Edge and Chrome extension](browser.md) from Extensions or load it from source.
- [x] Play one or two local tracks with native captions, per-line text direction, swap and timing controls.
- [ ] Verify permissions, installation and fullscreen playback in both browsers on Windows using the [acceptance checks](browser.md#acceptance-checks).

## 1.3.0 — Media discovery and richer metadata

- [x] Browse popular movies and series on demand with the existing Cinemeta connection.
- [x] Filter the current gallery by genre and year. Restore filters when returning from subtitle results.
- [x] Show optional title details without blocking subtitle lookup. Validate the returned title ID and type before attaching metadata.
- [ ] Complete the [Windows gallery checks](../POSTERS.md#manual-verification-before-release), including keyboard, touch and unavailable catalogs.

See the [UI roadmap](ui-redesign-roadmap.md) for interaction details and performance targets.
