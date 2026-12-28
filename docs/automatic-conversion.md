# Offline dual conversion

Open an editable file and add a reference. Once both files have metadata, the desktop editor starts a background pass. Conflicting release identifiers, year, episode or edition leave the decision to start Smart Sync to you. FPS is a hint when both tracks have rates. Video source, platform and audio tags alone cannot establish a frame rate.

The editor converts the working copy as soon as the analysis finishes. Smart Sync runs the same conversion on demand. Undo reverses the batch. Review is optional and discarding a review leaves the conversion intact. Preview Smart Sync in settings still previews conservative choices before applying them. The original files stay untouched. Swapping immediately after automatic conversion uses the original track as reference.

The fitted clock narrows the search. Manual links partition the search into independent ranges. The converter aligns each range in both directions. Strong matches and unambiguous groups corroborated in reverse use the reference start and end exactly. A speaker, punctuation or reading-speed warning alone cannot veto timing. Automatic groups remain distinct from manual anchors.

Splits and merges preserve word order. Whole-cue italics and simple right-to-left embeddings can be reopened on split pieces. Mixed styles, conflicting group boundaries and impossible splits can still require review. Extra signs and sounds stay separate. An unmatched cue can be shortened at a collision with a matched neighbor if it retains at least half its fitted duration. Larger conflicts go to review. Existing overlapping captions are preserved.

## Dune regression check

The figures below count original editable cues with exact exported intervals after automatic conversion. The reference column names the locked track. The input files stay outside the repository.

| Editable | Reference | Automatic | Coverage |
| --- | --- | ---: | ---: |
| Arabic WiLDCAT | German | 1149/1207 | 95.19% |
| German | Arabic WiLDCAT | 1061/1112 | 95.41% |
| Arabic alternate | German | 1211/1257 | 96.34% |
| German | Arabic alternate | 1064/1112 | 95.68% |
| German CC | German | 1103/1332 | 82.81% |
| German | German CC | 1106/1112 | 99.46% |
| English SDH BluRay | German | 1073/1703 | 63.01% |
| German | English SDH BluRay | 935/1112 | 84.08% |
| English SDH RARBG | German | 1066/1686 | 63.23% |
| German | English SDH RARBG | 953/1112 | 85.70% |

## Dictionary and attribution

The desktop and browser share browser/concepts.mjs. Its dictionary data is adapted from [German Wiktionary contributors](https://de.wiktionary.org/) via [Kaikki / Wiktextract](https://kaikki.org/dewiktionary/rawdata.html), German edition, 2026-12-01 dump. The adapted data is distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The separate application code retains its own license.

The generator retains German senses with Arabic translations, the available English equivalents, associated synonyms, short expressions and single-word forms. It groups by sense, lowercases, filters and deduplicates entries. There are 4,743 rows in this snapshot. Ambiguous forms are excluded from direct lookup. A small curated lexicon takes precedence for short replies. The full dump is unnecessary at runtime.

To regenerate with a downloaded German edition raw gzip, run:

    python scripts/build_dictionary.py raw-wiktextract-data.jsonl.gz browser/concepts.mjs

The source gzip SHA-256 was 509e57bd4a92ae2ff7723634bb38d988d3ca86f7d490495b9ffe241aed27a474. Kaikki updates the download regularly. Update the attribution dates and digest for a new snapshot.

## Local verification

Set SUBLOADER_A and SUBLOADER_B to absolute SRT paths and run in a fresh profile:

    cargo test --bin subloader benchmark_pair -- --ignored --nocapture

Runs both orientations. The numerator counts original editable cues in automatic groups whose exported and reparsed intervals exactly match the reference. The denominator includes every editable cue, including gaps and sound descriptions. Review counts refer to groups. This measures automatic coverage. To measure correctness independently, compare the selected cue groups and sentence boundaries with a human-aligned reference.

The test applies the default selection, serializes and reparses SRT in memory, checks words, order and reference integrity, and undoes the conversion. No subtitle fixtures or absolute paths are included in the repository.
