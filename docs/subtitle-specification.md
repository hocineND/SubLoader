# Subtitle processing rules

Inputs are limited to 4 MiB, 50,000 cues and 64 KiB per cue. Merged or edited text has a 16 MiB bound. Auto recognizes Unicode. Select Windows-1250, 1252 or 1256 explicitly for legacy sources.

| Operation | Baseline behavior |
| --- | --- |
| Timing | Shift signed milliseconds. Clip starts crossing zero and omit cues ending at or before zero |
| Bilingual merge | Split at exact cue boundaries. Active top text precedes bottom text on separate lines. Retain unmatched intervals. Output SRT |
| Encoding | Rewrite decoded text as UTF-8 |
| Editor | Apply valid cue text and times in memory before saving |
| Format | Convert plain dialogue and timing between SRT, WebVTT, ASS and SSA. Lose positioning, styles and identifiers. Round ASS/SSA starts down and ends up to centiseconds. Reject drawing overrides |
| Cleaning | Trim trailing ASCII spaces and tabs, remove identical text at identical times, optionally stable-sort. Renumber on export |
| Validation | Inspect numbering, timing, ordering, duplicates, overlaps and empty dialogue. Flag durations outside 0.5–7 s and speeds above 20 Unicode characters/s including markup. These are heuristics |
| Sync | Estimate offset or linear drift from unique normalized same-language dialogue. Require six anchors, 80% agreement within 350 ms and adequate timeline coverage. Minimum span 30 s or 120 s for drift. Limits ±10 minutes and ±10% drift |

Only Format accepts non-SRT input. Sync does not decode media. For a proposed change to exact splitting see [BH-003](../BUG_HUNT.md).
