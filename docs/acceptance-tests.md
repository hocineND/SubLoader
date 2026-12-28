# German and Arabic subtitle check

[Handbook](README.md) · [Windows acceptance](windows-acceptance.md)

Use the two synthetic UTF-8 samples below. The Arabic greeting starts 84 ms early and ends 82 ms late. A second Arabic line has no German counterpart. That line should survive both modes.

1. Save [morning.de.srt](samples/morning.de.srt) and [morning.ar.srt](samples/morning.ar.srt) locally. On GitHub, use **Download raw file** on each sample.
2. In **Dual subtitles** choose German as the top track and Arabic as the bottom track. Open **Timing, encoding and downloads**.
3. Try each tolerance below and choose **Generate preview** after changing the value. Compare the times with the table. Use different output filenames for the two runs.

| Tolerance | Expected merged intervals, in seconds | One track only |
| --- | --- | --- |
| 0 ms | 1.016–1.100 Arabic, 1.100–3.100 both, 3.100–3.182 Arabic, 5.000–6.000 Arabic | Three intervals |
| 200 ms | 1.100–3.100 both, 5.000–6.000 Arabic | One interval |

The first SRT block at 200 ms should have two dialogue lines.

```text
1
00:00:01,100 --> 00:00:03,100
Guten Morgen!
صباح الخير!
```

## Locate playback problems

| Check | Expected result |
| --- | --- |
| Compare → One track only | At 200 ms only the farewell `إلى اللقاء.` appears. Clearing the filter restores the greeting. |
| SRT and WebVTT | Open each export as text and confirm the physical line break. If a player joins the languages, try the same file in a second player. Record which import path loses the line break. |
| ASS with separate positions | Expect three dialogue events at 200 ms. The two greetings have distinct positions and the farewell remains. Check placement in an ASS-capable player. |
| Arabic rendering | Look for joined letters, correct direction and punctuation. Check the raw Unicode text separately from the rendered preview. |
| Mixed-direction editing | In a disposable copy, edit the digits in `موعد 12:30 Berlin`. Apply, save and reopen. Check that only the digits changed. |
| File safety | Cancel an export, then try an existing filename. Confirm the original stays intact and an unused name works. |

Record the commit, Windows version, scaling, player and version, file format, expected result and actual result. Use synthetic text and exclude credentials and personal paths. Keep unsupported formats separate from playback failures.

See the [historical Bazarr+ audit](audits/bazarr-plus.md) for additional timing cases, including split lines, an inserted scene and sparse dialogue.
