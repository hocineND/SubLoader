# SubLoader · two-track sync

For the common Arabic/German case, choose the Arabic subtitles as the **timing reference** and let SubLoader move the German lines. The reference stays fixed. All timing work happens locally. The tool uses the words already in the files. It keeps the existing wording. Automatic matches are estimates, so check the preview before exporting.

## Start with confirmed matches in the editor

[Open the two example tracks](editor-buttons.md#match-lines-in-dual-mode) to try a manual match. Drag between the two cells in either direction or click one on each side in **Match** mode. On release the editable cue takes both timestamps from the locked cue. **Undo** restores the link and timing together. **Unlink match** keeps the timing.

- Hold **Ctrl**, select consecutive cues on both sides and release **Ctrl**. Equal groups take the reference intervals in order. With unequal groups, the editor splits or joins the editable text while preserving word order and punctuation. Each resulting cue takes its own reference interval, including any silence between cues.
- One confirmed pair supplies a delay. Two surrounding matches can also determine a local change in speed. The editor remembers the pre-match interval for the next sync so an immediate timing edit still helps neighbouring cues.
- Linked groups override typed pairs. If a group combines speakers, sounds or protected formatting, the editor can keep the link and warn you to adjust the text manually. Export the edited copy to keep new cue boundaries.

## Review offline matches

Drop [intervals.de.srt](samples/intervals.de.srt) and [intervals.ar.srt](samples/intervals.ar.srt) into the editor and choose **Smart Sync**. The first cue takes both Arabic times. The German letter splits into two parts with an 84 ms pause. The Arabic question that follows has no German counterpart. The final two German cues merge. Try **Review** to see a sentence with an uncertain break.

![Review Smart Sync with exact times, a split letter, an unmatched Arabic question and an optional suggestion](images/smart-sync-review.png)

| Label | Result when you choose Apply Sync |
| --- | --- |
| Manual | Confirmed matches take priority over automatic proposals. |
| High confidence | Both timestamps come directly from the reference, even if the overall delay is zero. |
| Review | The original stays unless you check **Include group**. Hover over the checkbox for details or over a cue to read its full text. If no safe break is available, edit the cues manually. |
| Overlap | Applying this change alone would overlap a neighbouring cue. Check adjacent groups together. You can find these suggestions under **Review**. |
| Unmatched | No text is created on the missing side. Unpaired cues keep independent intervals and can follow the overall timing correction. |

**Apply Sync** changes only the editable track. **Discard** closes this preview without reverting earlier manual changes. **Undo** reverses an applied batch in one step.

Smart Sync flags splits and merges for review when the tracks disagree about repeated lines, questions or speaker turns. It also checks for more than two lines on screen or a sharp jump in reading speed between parts. If applying only some changes would cause an overlap, the preview stays open and identifies the affected cues. Overlaps already present in the original dialogue or copied from matching reference intervals are allowed.

The editor compares nearby groups of up to three consecutive cues per track. A dynamic programming pass finds an ordered set of nonoverlapping matches between manual anchors. It weighs timing overlap, duration, punctuation, sentence counts and shared dictionary terms, names and numbers. A second pass looks for word boundaries using the reference durations. Very short clips can use local overlap even when there is too little evidence for a global delay. Ambiguity, competing speakers, inline styling and missing lines can require manual review.

This runs offline by default. Local Qwen3 remains an optional fallback for estimating the overall timing. It is off by default. The separate translation tool is unnecessary for this workflow.

## Match recurring endings

Keep the track that fits the video selected as **Timing reference**. A German line can start at the correct time and remain visible for a fraction of a second after the Arabic line disappears. That brief extra interval can look like missing dialogue in the comparison. The recurring-end heuristic below is a separate timing aid for comparison, the extension and the initial timing estimate. The editor also checks each individual matched interval as described above. The heuristic changes only the other track’s end time. It preserves all text and requires no model.

For example, the original German line at 00:20.229 ends at 00:22.147. Its Arabic counterpart ends at 00:21.813. When a nearby pair repeats the same difference, the German line can end 334 ms earlier. [Try both files](acceptance-tests.md#recurring-end-times).

- Both starts must be within 120 ms. The two lines must share at least 600 ms and 70% of the longer duration. The pair must be unambiguous and isolated from adjacent lines.
- The difference must be at most 500 ms and recur in the same direction within 30 lines, allowing 40 ms variation. Each pair takes its own reference ending. A single unexplained difference stays as it was.
- On desktop, **Dual subtitles → Options** controls the additional end correction. The existing 200 ms tolerance still applies separately to starts and ends. A tolerance of zero disables both adjustments. **Swap tracks** changes placement without changing which file supplies the timing.
- The extension applies the end correction when adding both tracks. Automatic Smart Sync on desktop and in the extension also checks endings after fitting the timeline. Manual timings and explicit pins keep their own rules. Uncheck **Match recurring endings** to opt out.

The desktop preview below uses the example files. Two matched endings leave just one genuinely unpaired German line.

![Dual subtitles preview with the Arabic timing reference selected, two matched endings, and one German-only line](images/dual-subtitles.png)

## Try a two-second correction

Load [Arabic-reference.srt](samples/smart-sync/Arabic-reference.srt) as the timing reference and [German-original.srt](samples/smart-sync/German-original.srt) as the track to correct. Select Automatic with offset and speed detection enabled, leave the pairs field empty and leave Qwen3 unchecked. Preview the result. Four lines are too few for the usual five-start timing pattern. Dictionary matching should find a +2,000 ms delay and a factor of 1. The first German line moves from 00:00:10 to 00:00:12. Compare a German-only export with [German-expected.srt](samples/smart-sync/German-expected.srt).

## How automatic matching works

1. **Timing** compares the spacing of cue starts. Choose **Different cuts** if a break or missing scene changes the delay. For example, a +2 s shift followed by an extra 30 s break in the reference needs +32 s after the break.
2. **Dictionary** runs when timing is inconclusive. The app and extension share a small Arabic, German and English vocabulary. They look for distinctive words, numbers such as ٣٥٠ and 350, names and nearby dialogue in order. These clues can miss paraphrases or repeated dialogue.
3. **Local Qwen3** runs only when enabled and both earlier checks fail. It compares the meaning of selected lines and proposes matching points. The resulting timing must still pass the consistency check. If it cannot, pin matching lines manually. Manual settings, Pair lines and your own pins take priority.

## Optional setup for Qwen3

Leave the checkbox off for the lowest CPU and memory use. No model is included or downloaded by SubLoader. To enable the fallback, install [Ollama](https://ollama.com/download) locally, start it, and download the embedding model once with this command.

```
ollama pull qwen3-embedding:0.6b
```

Check the local Qwen3 option before previewing. The extension may request permission for 127.0.0.1. The model endpoint is fixed at http://127.0.0.1:11434 on this computer. If Ollama blocks the browser origin, allow the exact extension origin in OLLAMA_ORIGINS (for example, chrome-extension://YOUR_EXTENSION_ID with your actual ID) and restart Ollama. See the [Ollama FAQ](https://docs.ollama.com/faq). Keep the service local.

The fallback sends at most 96 cues per track, up to 256 characters each, to the local service. It requests two CPU threads, batches of up to eight and unloading after the final batch. Ollama controls actual memory use. If Ollama is unavailable or times out, pin matching lines. You can always use timing and dictionary matching without Ollama.

## Use it in the extension

1. In SubLoader choose **Extensions → Save browser extension ZIP…**. Unzip the browser package into a permanent folder. In Edge or Chrome open the extensions page, enable Developer mode, select **Load unpacked** and choose the folder containing manifest.json. If updating an unpacked copy in place, replace its files and reload the extension.
2. With the video open, choose the top and bottom subtitles as usual. Expand **Sync before playback**. Select **Top** or **Bottom** as the timing reference. The reference can be either language.
3. Choose **Auto · offset and speed** and **Preview sync**. Inspect the changes at the beginning, middle and end. Use **Apply synced tracks** to send the preview to the selected player. Closing the popup discards an unapplied preview. The selected video page can read applied captions.
4. For editable anchors or downloads, open **Sync two tracks** at the top of the popup. This separate page has its own file pickers. Select the files and encodings again. Review the result and save **Corrected SRT** for the other track alone or **Bilingual SRT** for both languages. The subtitle reader strips styling and metadata. Use separate tracks for independent positions and styling.

The existing [Match timing editor](browser.md#match-subtitle-timing) also supports moving text between groups when the translation uses different line breaks.

## Use it on desktop

Open the track to correct in the [editor](editor-buttons.md) and drop the correctly timed subtitle into the same window. Choose **Smart Sync**, review the changes and select **Apply Sync** to update the working copy. Ctrl+S opens **Export**.

For an independent preview, use **Timing → Advanced timing and SRT export…**. Choose the reference and method, then click **Generate preview**. **Export SRT copy…** writes a new file. The two editor tracks stay unchanged.

To match translated wording, select **Translate**, set the reference language as the target and approve the engine. After translation, choose **Preview translation-based sync**. Only timing changes can be applied to the editable track.

## Choose a method

| Situation | What to use |
| --- | --- |
| The German lines always appear 350 ms late | Detect offset alone, or use Manual with factor 1 and offset −350 ms. Type a normal minus sign. |
| Timing starts right but drifts | Detect speed. With no offset the factor scales every timestamp from time zero. |
| The opening and playback speed differ | Detect both. Manual accepts 0,97 or 0.97 plus a signed offset. A 10,000 ms start with factor 0.97 and +350 ms moves to 10,050 ms. |
| A known frame-rate conversion | In Manual choose a source → target FPS shortcut. Time factor equals source FPS divided by target FPS. The 23.976 preset uses 24000/1001. |
| A recap, commercial or missing scene changes the delay halfway through | Select Different cuts. Leave pairs blank to infer timing jumps. Review the flagged boundaries. |
| The German translator split one line into two or combined two short lines | Pair lines, which groups cues onto reference intervals and flags gaps. Review skipped lines before saving. |
| Pattern detection is uncertain | Choose matching lines yourself. Use two widely separated pairs for a speed estimate. |

**Fine-tune in Manual** copies a single estimated factor and rounds the offset to whole milliseconds. Adjust either number and preview again. Time changes apply to both the start and end. Partial starts before zero are clipped. A correction that erases a full cue or reverses the order is refused.

### Pin the lines you recognize

Use the line picker to read each track. On desktop, generate a preview first. The picker remains available when the files parsed correctly but automatic timing failed. Numbers count parsed cues from 1. In the pairs field, `12=15, 98=102` means reference line 12 matches other line 15 and reference 98 matches other 102. Use increasing pairs.

- With both automatic options checked, one pair estimates delay. Two estimate speed and delay. More pairs help identify inconsistent matches.
- Different cuts with pins uses continuous interpolation. Pin the last matching line before and the first matching line after each edit. Add pairs near the beginning and end. Without pins, this mode looks for abrupt steps.
- Pair lines forces the selected pairs to match exactly. It can group up to two cues on either side. An unmatched line in the other language is excluded because there is no reference time for it. In ordinary timing modes every source line stays in the corrected track.

### What the preview can tell you

The first automatic check compares patterns of five nearby line starts. It needs enough distinctive patterns across the episode. It can refuse sparse dialogue, repeated rhythms or unrelated versions. For automatic speed detection the allowed time factor ranges from 0.85 to 1.18. Manual input accepts 0.1 to 10. Large edits, reordering and dubbed dialogue may require manual pairs. The preview uses the nearest reference start. A small timing error cannot confirm a translation. Check the first and last scenes, skipped lines, possible cuts, overlaps and large timing gaps. The Review only filter never changes the export.

Timing modes preserve cue boundaries after the calculated transformation. Bilingual export divides the timeline wherever either language changes. Pair lines instead uses reference intervals, with a limit of 20 million cue combinations. The browser accepts files up to 4 MiB and 12,000 cues each. Desktop sync uses SRT files up to 4 MiB and 50,000 cues each.

### Background reading

- [Subtitle Edit synchronization](https://www.nikse.dk/subtitleedit/help) covers timing shifts, synchronization points and frame rates.
- [alass](https://github.com/kaegi/alass) describes cross-language timing alignment and splits from alternate edits.
- [ffsubsync](https://ffsubsync.readthedocs.io/en/latest/how_it_works.html) describes an alternative based on subtitle activity or speech detection. These builds use subtitle timing and text. They do not read audio.
