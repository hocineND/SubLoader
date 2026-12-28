# Subtitle metadata: one record for Downloads, Library, Editor and export

## Workflow

- Downloads retain the provider subtitle ID, provider release information and supported metadata fields (including explicit FPS, duration, language, identifiers, SDH/forced flags, uploader, ratings and download counts when supplied).
- ZIP extraction keeps its original archive name and each safe member path, associates an NFO only with the matching member and identifies season/episode and language using per-member evidence. ZIP-only downloads keep an index record too; importing a file extracted outside the app does not automatically reconstruct its missing provider record.
- Local imports use the same inventory. Filename clues include title/year/episode, language, SDH/forced, source, resolution, codec, HDR/Dolby Vision, audio, edition and release group. Content inspection records cue density/last end, likely language, hearing-impaired and styling clues, and hash. Ambiguous values remain unknown.
- The Properties view is accessible from a file's Library menu or Editor > More > Subtitle properties (also on the wide Dual toolbar). It lists source of evidence, competing values and local corrections. The editor's track selectors expose technical metadata in their tooltips. Library uses corrected identity, language and technical fields when supplied.
- Properties are local to the inventory. No credential, provider download URL or media is transmitted by the panel. Corrections do not change subtitle text or file names.

## Confidence and timing

Priority is explicit user correction, provider, matched archive/NFO, filename clue, then content inference. Original evidence remains visible under the selected value; competing values are not silently averaged. Per-member clues retain their provenance. The source of a claimed value does not guarantee its accuracy.

Release metadata can flag different sources, editions, episode/identity, platforms or frame rates. BluRay, WEB-DL, DDP, DTS, Atmos, codecs and resolution never establish exact timing just by their presence. A truly measured media runtime is different from the last subtitle cue's end.

The candidate frame-rate correction follows source FPS / reference FPS. For example, 25 / 23.976 ≈ 1.042709. Ordinary timing/dictionary evidence takes priority even when a metadata ratio disagrees; manual anchors and adaptive cut mode retain their existing behavior. If automatic matching fails and both explicit, non-conflicting FPS values exist, Smart Sync may restrict its rhythm search near the ratio. At least five sufficiently distributed independent timing matches must confirm it before any proposal is generated. The output remains subject to normal review, and unknown or conflicting FPS disables this hint. The ratio is not forced onto the subtitle.

## Exports

Editor copies inherit the originating release record, original member, and accumulated applied-sync notes and reference path. A new copy receives its own timestamp, hash, and file format. Applied notes record editing history, not proof that every dialogue cue or the final cut is correct (including when an edit was subsequently undone). A retimed derived copy displays the original FPS separately; it is not automatically treated as an established output clock. Bilingual exports are identified as such. Exported subtitle formats themselves cannot represent all this information; the metadata index remains local.

## Boundaries

Existing index files are migrated by serde defaults. No provider can supply fields it does not expose; the application retains recognized public facts rather than storing arbitrary response payloads, download URLs or credentials. Filename/content guesses do not identify a hidden release with certainty, and split/merge/SDH improvements remain governed by the existing Smart Sync review workflow. A real Windows UI run and the exact user's German/German and German/Arabic pairs are still needed to verify end-to-end behavior.
