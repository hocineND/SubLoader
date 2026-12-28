# German and Arabic subtitle check

[Handbook](README.md) · [Windows acceptance](windows-acceptance.md)

Use the two synthetic UTF-8 samples below. The Arabic greeting starts 84 ms early and ends 82 ms late. A second Arabic line has no German counterpart. That line should survive both modes.

1. Save [morning.de.srt](samples/morning.de.srt) and [morning.ar.srt](samples/morning.ar.srt) locally. On GitHub, use **Download raw file** on each sample.
2. In **Dual subtitles** choose German as the top track and Arabic as the bottom track. Select German as **Timing reference** for the table below. Open **Options**.
3. Try each **Timing tolerance (ms)** below and choose **Return to preview** after changing the value. Compare the times with the table. Use different output filenames for the two runs.

| Tolerance | Expected merged intervals, in seconds | One track only | Timing overlap |
| --- | --- | --- | --- |
| 0 ms | 1.016–1.100 Arabic, 1.100–3.100 both, 3.100–3.182 Arabic, 5.000–6.000 Arabic | Three intervals | 63% |
| 200 ms | 1.100–3.100 both, 5.000–6.000 Arabic | One interval | 67% |

**Options → Protect RTL punctuation in exports** is enabled by default. It adds invisible right-to-left marks around affected lines to keep punctuation with Arabic dialogue in players that assume left-to-right text. Disable it for a byte-for-byte dialogue comparison with the example below. The preview and source files stay unchanged.

At 200 ms both tracks appear for two of the three subtitled seconds. No shift should be suggested for this short sample. With **One track only** selected, export the SRT. The first block should still have two dialogue lines.

```text
1
00:00:01,100 --> 00:00:03,100
Guten Morgen!
صباح الخير!
```

## Check a longer pair

- **Late gap** — use two copies of a file with 603 non-overlapping, separated cues. Remove cue 580 from the bottom copy. Check page 19 using the page number, then try the arrows. **One track only** should find that gap directly. Export SRT with the filter active and check all 603 intervals.
- **Constant delay** — take a subtitle with varied, well-spaced cues across several minutes. Use **Tools → Timing** to save a copy delayed by 2,500 ms. Load the original on top and the delayed copy below. Expect a suggestion to move the bottom track 2.5 seconds earlier. Compare exports before **Preview shift**, after it and after **Undo shift**. The shifted preview should reach 100% overlap. The first and last exports should match and the inputs should stay unchanged.
- **Conflicting episodes** — copy the same two files into one folder as `Morning.S02E03.de.srt` and `Morning.S02E04.ar.srt`. Load both. Expect an episode warning and no shift suggestion, even though the timing pattern matches. Manual export should remain available.

## Locate playback problems

| Check | Expected result |
| --- | --- |
| Compare → One track only | At 200 ms only the farewell `إلى اللقاء.` appears. Clearing the filter restores the greeting. |
| SRT and WebVTT | Open each export as text and confirm the physical line break. If a player joins the languages, try the same file in a second player. Record which import path loses the line break. |
| ASS · separate and ASS · reversed | Expect three events at 200 ms in each file. German changes from Top to Bottom and Arabic from Bottom to Top, including the farewell. The greeting stays at 1.100–3.100 s in both. Check placement in an ASS-capable player. |
| Arabic rendering | Look for joined letters, correct direction and punctuation. Check the raw Unicode text separately from the rendered preview. |
| Mixed-direction editing | In a disposable copy, edit the digits in `موعد 12:30 Berlin`. Apply, save and reopen. Check that only the digits changed. |
| File safety | Cancel an export, then try an existing filename. Confirm the original stays intact and an unused name works. |

Record the commit, Windows version, scaling, player and version, file format, expected result and actual result. Use synthetic text and exclude credentials and personal paths. Keep unsupported formats separate from playback failures.

See the [historical Bazarr+ audit](audits/bazarr-plus.md) for additional timing cases, including split lines, an inserted scene and sparse dialogue.

## Recurring end times

Use [the German track](samples/endings.de.srt) on top and [the Arabic track](samples/endings.ar.srt) below it. Keep Arabic as the timing reference. In **Dual subtitles**, leave the default 200 ms tolerance. Use **Compare** or the extension’s **Sync before playback** to check the pair.

- The second and fourth German lines end 334 and 333 ms later. With **Match recurring endings** enabled, the four pairs share the reference intervals. All starts and words stay unchanged. The genuinely unpaired fifth German line remains visible.
- Disable the option. The two short German-only intervals reappear alongside the single unmatched line. No lines should disappear.
- Set German as the reference and re-enable the option. Now the two Arabic ends move later. German stays on top. Check the exported SRT and both placement options in ASS.
