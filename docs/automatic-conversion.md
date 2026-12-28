# Offline dual conversion

Open an editable file and add a reference. Once both files have metadata, the desktop editor starts a background pass. Conflicting release identifiers, year, episode or edition leave the decision to start Smart Sync to you. FPS is a hint when both tracks have rates. Video source, platform and audio tags alone cannot establish a frame rate.

Confident matches copy both reference timestamps into the working copy automatically. Undo reverses the batch. **Review** is optional for unresolved groups. Existing manual anchors keep the conversion in preview until you apply it. The original files stay untouched. Unmatched cues keep the fitted clock and may include deliberate signs or sound effects. Swapping immediately after automatic conversion uses the original track as reference. Manual edits remain protected.

## Dictionary and attribution

The desktop and browser share browser/concepts.mjs. Its dictionary data is adapted from [German Wiktionary contributors](https://de.wiktionary.org/) via [Kaikki / Wiktextract](https://kaikki.org/dewiktionary/rawdata.html), German edition, 2026-12-01 dump. The adapted data is distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The separate application code retains its own license.

The generator retains German senses with Arabic translations, the available English equivalents, associated synonyms, short expressions and single-word forms. It groups by sense, lowercases, filters and deduplicates entries. There are 4,743 rows in this snapshot. Ambiguous forms are excluded from direct lookup. A small curated lexicon takes precedence for short replies. The full dump is unnecessary at runtime.

To regenerate with a downloaded German edition raw gzip, run:

    python scripts/build_dictionary.py raw-wiktextract-data.jsonl.gz browser/concepts.mjs

The source gzip SHA-256 was 509e57bd4a92ae2ff7723634bb38d988d3ca86f7d490495b9ffe241aed27a474. Kaikki updates the download regularly. Update the attribution dates and digest for a new snapshot.

## Local verification

Set SUBLOADER_A and SUBLOADER_B to absolute SRT paths and run in a fresh profile:

    cargo test --bin subloader benchmark_pair -- --ignored --nocapture

Runs both orientations. The numerator counts original editable cues in high-confidence groups whose proposed output intervals exactly match the reference. The denominator includes every editable cue, including gaps and sound descriptions. Review counts refer to groups. This measures automatic coverage. To measure correctness independently, compare the selected cue groups and sentence boundaries with a human-aligned reference.

The test applies the default selection, serializes and reparses SRT in memory, checks words, order and reference integrity, and undoes the conversion. No subtitle fixtures or absolute paths are included in the repository.
