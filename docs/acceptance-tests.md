# Acceptance checks

Use two new UTF-8 SRT files. Put the first block in top.srt and the second in bottom.srt.

```text
1
00:00:01,100 --> 00:00:03,100
Guten Morgen!
```

```text
1
00:00:01,016 --> 00:00:03,182
صباح الخير!

2
00:00:05,000 --> 00:00:06,000
إلى اللقاء.
```

| Check | Expected observation |
| --- | --- |
| BH-001 preview and export | Joined Arabic, readable punctuation and identical logical text on reopening |
| BH-002 inspect 1.100–3.100 s | One cue containing German, a physical newline and Arabic. Record actual display separately in each player |
| BH-003 baseline | Four cues. Arabic for 84 ms, both for 2,000 ms, Arabic for 82 ms, then the unmatched final cue |
| BH-003 candidate only | At 0 ms reproduce baseline. At 150 ms expect one paired cue at top times plus the unchanged final cue |
| BH-004 editor | Paste “موعد 12:30 Berlin” and select the digits. Replace them, apply, save and reopen. Only selected text changes |
| Unsaved changes | Edit a cue, try switching tools and closing. Return to editor preserves work. Revert resets the draft |
| File safety | Cancel save, then target an existing name. Original bytes stay intact. A fresh name succeeds |
| Conversion | Convert a plain SRT to VTT and back. Compare text and timing. Test ASS rounding separately |
| Cleaning and validation | Duplicate a cue and add a later repetition. Validation reports duplication. Cleaning preserves the later repetition |
| Sync | Two cues are insufficient. Expect rejection. Repeat with six distinct distributed matches shifted by one second over a minute and verify correction |
| Offline | Disable online search, query a configured local index and retrieve from the matching archive |

Record commit, Windows build, scale, player version, input encoding, steps, expected result, actual result and pass/fail/blocked. Exclude credentials and personal paths.

## Proposed bilingual regression checks

Use the [audit intervals](audits/bazarr-plus.md) with unique text for each source cue.

| Stage | Action | Pass condition |
| --- | --- | --- |
| v0.8.2 | Repeat the 84/82 ms example with a later Arabic cue | At 150 ms both edge fragments disappear and the later cue survives |
| v0.8.2 | Compare raw SRT, VTT and ASS in a browser player and desktop player | Record import support, displayed line count, Arabic joining and punctuation separately. Identify the first stage where a line break disappears |
| v0.8.4 | Pair one German cue with two successive Arabic cues and reverse the roles | Both short cues remain readable at their own times. No extra flashes across internal boundaries |
| v0.8.4 | Give German two lines and Arabic one. Swap ASS positions | Both German lines move together. Arabic remains separate. Times are unchanged and rounded intervals stay positive |
| v0.8.5 | Present only one pair 29 seconds apart, then insert an unmatched intro into a longer track | No automatic pairing on weak evidence. Rejecting a suggestion restores original timing |
| v0.8.5 | Save a German/Arabic preset and reopen with different files | Layout and timing settings return without reusing private dialogue or silently substituting forced subtitles |
| Backlog | Process two episodes with one missing language and a previous generated file | One new combination, one explicit skip, no generated file used as input or overwritten |
