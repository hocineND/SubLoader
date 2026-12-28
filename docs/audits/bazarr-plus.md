# Bazarr+ dual subtitle audit

This [historical review](https://github.com/hocineND/SubLoader/blob/6e02959c61452a08c61ff4405596598d632b7b83/docs/audits/bazarr-plus.md) compared pinned revisions. Its SubLoader observations refer to an early prototype. The experiments below are the original reviewer's results.

## What has changed in SubLoader

On `dev`, [Dual subtitles](../user-flows.md#combine-two-tracks) compares both timelines across the full file, flags intervals with just one track and offers a reversible shift when the same delay is supported throughout. The default boundary tolerance is 200 ms. **Swap tracks** changes the timing reference. **ASS · reversed** changes placement alone.

**Save 2 and review** uses release metadata. Dual subtitles now offers optional drift preview and comparison against a translated SRT. See the [roadmap](../roadmap.md) for remaining semantic matching work. Use the [German and Arabic example](../acceptance-tests.md) to check that a timing correction keeps unmatched text.

## Scope and evidence

Reviewed [Bazarr+ f753c3e](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/README.md), SubLoader main 65f5dcb and [candidate PR #5](https://github.com/hocineND/SubLoader/pull/5) at c075efc. The experiments below ran the actual Python detection, alignment and emission functions with synthetic event objects supplying start, end and plaintext. They bypassed file parsing, provider calls, application setup and playback. The full Python dependency set was unavailable. SubLoader comparisons are source review only.

## From files to a combined subtitle

1. **Selection.** The [guide](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/site/guides/subtitle-processing.html) describes profile, manual and bulk composition. [Rules](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/bazarr/subtitles/tools/combine/rules.py) look for existing single-language SRT files, prefer plain over hearing-impaired over forced and resolve filename ties deterministically. They exclude generated combinations and named sync outputs. A missing language prevents composition. For SubLoader show which input is absent and require an explicit choice before substituting a forced-only track.
2. **Decoding.** The [composer](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/bazarr/subtitles/tools/combine/composer.py) checks UTF-32 before UTF-16 BOMs, then UTF-8 BOM, strict UTF-8 and finally a legacy encoding guess. It reads events through pysubs2 and emits plaintext. A guessed Arabic code page needs confirmation. Keep explicit Windows-1256 and a readable preview. Decoding, glyph coverage, shaping and caret movement need separate tests.
3. **Matching.** The [detector](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/bazarr/subtitles/tools/combine/aligner.py) classifies each secondary independently against the primary. It uses starts alone for the first two modes. Output takes its timestamps from the primary in every mode.
4. **Writing.** The composer returns UTF-8 bytes. [Orchestration](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/bazarr/subtitles/tools/combine/main.py), [naming](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/bazarr/subtitles/tools/combine/naming.py) and [batch handling](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/bazarr/subtitles/tools/combine/batch.py) manage generated files and job summaries. Borrow recognizable names such as film.de.combined-ar.ass. Keep SubLoader's create-new policy even when switching formats. Bazarr+ can remove stale alternate formats.

## Matching decisions

For cue counts differing by at most two, compare starts by index over the shared prefix. Let spread be maximum minus minimum start difference and m the integer median difference in milliseconds. Apply the first matching rule.

| Mode | Condition | Result and risk |
| --- | --- | --- |
| Sibling | Spread <200 ms and absolute m <200 ms | Pair by index. Extra secondary cues disappear |
| Offset | Spread <500 ms and absolute m ≤30,000 ms | Shift a copy, then pair by index. The pairing function reads only text, so the shift itself changes neither output timestamps nor pair selection |
| Overlap | Remaining cases, including empty input | Pick the first largest overlap ≥100 ms for each primary. A secondary can be reused. Other matches and isolated secondary dialogue disappear |

The overlap loop scans every secondary for every primary. At 2,000 cues per track that is four million comparisons, or eight million for two secondary tracks. These counts describe the number of comparisons. The review did not measure execution time. For large inputs use sorted intervals with bounded active work and test densely overlapping files.

## Reproduced edge cases

Each row is independent. Intervals are milliseconds. G and A denote German and Arabic by input order. The first row uses the reported timing plus a synthetic unmatched cue.

| German intervals | Arabic intervals | Observed Bazarr+ result |
| --- | --- | --- |
| 18060–20062 | 17976–20144, 22000–23000 | Sibling. One clean pair, later Arabic omitted |
| 0–3000, 5000–6000 | 0–1400, 1400–3000, 5000–6000 | Overlap. First German cue gets only the longer second Arabic cue |
| 0–1000, 1100–2100, 5000–6000 | 0–2100, 5000–6000 | Overlap. First Arabic cue appears twice |
| 0–1000 | 29000–30000 | Offset. A single pair 29 seconds apart is accepted without further evidence |
| 0–1000, 2000–3000 | 901–1100, 2900–3100, 8000–9000, 10000–11000, 12000–13000 | Overlap. 99 ms rejected, 100 ms accepted |
| 1001–1009 | 1001–1009 | ASS floors both endpoints to 1.00 s, producing zero duration |

The [alignment tests](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/tests/bazarr/test_combine_aligner.py) cover identical starts, a four-second offset, independent tracks and no overlap. [Composer tests](https://github.com/LavX/bazarr/blob/f753c3e3a77dabed373392ac5489067a0422ec20/tests/bazarr/test_combine_composer.py) cover three languages, encodings, line endings and ASS styles. Add the table above to SubLoader regression coverage with preservation as the expected outcome.

## Layout and playback

| Export | Bazarr+ | SubLoader at c075efc |
| --- | --- | --- |
| SRT | One block per primary with physical line breaks | Merged intervals with physical line breaks |
| WebVTT | Unavailable in this composer | Multiline cues |
| ASS | Separate events, primary bottom (2), second top (8), third middle (5). Fixed Arial 20 | One Default event per merged interval with a hard line break. One style controls both languages |

For the first experiment, SRT contained two physical dialogue lines. ASS emitted two events with distinct styles. A browser screenshot alone cannot distinguish exporter, importer and renderer behavior. Check the original file, the player import result where available, and the same file in a second player. Record unsupported formats separately. ASS positioning depends on renderer support.

[PR #5 timing](https://github.com/hocineND/SubLoader/blob/c075efc369c85984df708f7033e60dbc0e0fd0b9/src/subtitle_ops.rs) adjusts nearby overlapping lower-track boundaries, guards neighboring cues and then runs the merge. The [UI](https://github.com/hocineND/SubLoader/blob/c075efc369c85984df708f7033e60dbc0e0fd0b9/src/tools_ui.rs) defaults to 150 ms with zero for exact timing. This addresses the 84/82 ms edges without automatically discarding the standalone Arabic cue. [Export](https://github.com/hocineND/SubLoader/blob/c075efc369c85984df708f7033e60dbc0e0fd0b9/src/subtitle_formats.rs) has hard-break tests. Neither a timing adjustment nor an ASS style repairs a missing font in the Windows preview.

## Original design proposals

- Preserve track identity, original cue IDs, logical Unicode text and original/adjusted times through preview. Splitting a flattened string at the first newline cannot recover a multiline speaker's track.
- Offer stacked text and separate ASS positions. Default to the user's chosen order. Swap placement without swapping the timing reference. Keep original timing for independently positioned ASS unless adjustment is selected.
- Count paired, unmatched, reused, ambiguous and adjusted cues by source ID. Show representative examples and jump to each warning. Every original nonempty cue must be traceable in output or explicitly excluded by the user.
- Suggest a global shift only with evidence across the timeline. Compare beginning, middle and end. Suppress automatic proposals on sparse input, credits, inserted scenes or inconsistent drift. Keep the existing same-language Sync workflow separate.
- Introduce profiles and batch processing after two-track fidelity passes. Treat each episode independently, skip incomplete pairs with a reason and preserve originals. Defer trilingual layout until collisions and reading load are tested.

See the [roadmap](../roadmap.md) and [acceptance suite](../acceptance-tests.md).
