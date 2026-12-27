# Defect register

Use [the synthetic fixture](docs/acceptance-tests.md) and record results against a specific build. All four entries remain open for verification.

| ID | Evidence and impact | Closure check |
| --- | --- | --- |
| BH-001 | Reported squares in Arabic preview. Arabic visible in playback suggests a display issue. Font coverage and shaping need separate checks | Read joined Arabic in preview and editor, then compare saved Unicode text |
| BH-002 | Reported German and Arabic on one player line. Cause unresolved | Inspect raw line breaks and compare the same file across two players. Document player limitations and verify any exporter fix |
| BH-003 | Reported 84 ms and 82 ms fragments. Exact splitting explains short edge intervals | Compare zero tolerance with candidate 150 ms. Preserve unmatched cues and legitimate short dialogue |
| BH-004 | RTL caret movement and selection are a verification risk. No confirmed reproduction here | Exercise mixed Arabic, Latin and digits with keyboard selection, deletion, paste and undo where available |

Append build, reproduction, expected and actual output, fix reference and retest evidence. Reopen under the same ID on recurrence and retain previous outcomes.
