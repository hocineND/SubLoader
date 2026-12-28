# SubLoader desktop editor

Open **Editor** with **Ctrl+3**. The empty table accepts local SRT, WebVTT, ASS and SSA subtitles. Choose **Open subtitles** or drop a file. The toolbar sits below the grid and above the timeline.

![Empty editor with a drop target and Open subtitles](images/editor-empty.png)

One file fills the editable column. Select a cue to edit its text or timing. **Preview** shows the media pane. Drop a second subtitle to activate **Dual** without losing your edits or moving the playhead. The new file becomes the locked reference.

![The editor with a single German track](images/editor-single.png)

You can also drop two files together. For a recognized German and Arabic pair, German is editable and Arabic supplies the timing. Otherwise the first is editable and the second is locked. Use **Swap tracks** to reverse them. For an existing pair use the track buttons to replace either file.

Choose **Dual** or press **Ctrl+D** to reveal the track selectors, **Match**, timing settings and **Smart Sync**. A second click hides the reference without removing your matches. **Ctrl+7** always opens Dual in this editor.

## Match lines in Dual mode

1. Open [spark.de.srt](samples/spark.de.srt). Select **Dual** and use **Choose reference** to load [spark.ar.srt](samples/spark.ar.srt). The blue German track is editable. The green Arabic track is locked. The two outer columns show start above end.
2. Drag **Warte kurz.** from German row 1 onto **انتظر لحظة.** in Arabic row 2. Release the mouse. The German cue immediately changes to 00:13.000–00:14.600, the same interval as the Arabic translation. The first Arabic cue describes laughter. The cue numbers belong to the files. A blank cell shows where a track has no matching cue.
3. For a group, hold **Ctrl**, click **Komm mal her!** and **Schau mal!** on the left and **تعال هنا وانظر!** on the right. Release **Ctrl**. Both German lines now share the Arabic interval of 00:22.900–00:26.500. A group can contain several consecutive cues on either side. Match groups in dialogue order so their connecting lines do not cross.
4. Choose **Smart Sync**. Check the original, reference and proposed intervals. Select **Review** to see uncertain groups. Check **Include group** for each suggestion you want. **Discard** leaves the earlier manual edits in place. **Apply Sync** accepts the selected changes in one undoable step.
5. Choose **Export → Save a copy**. For a German-only SRT, leave bilingual export unchecked.

![A temporary arrow connects Warte kurz to the second Arabic row while both original timelines remain visible](images/editor.png)

Outside Edit, drag and Ctrl-click work immediately. In Edit, Ctrl-click (or Shift-click for a range) keeps the selection visible after releasing the keys. **Select +** works without a keyboard; choose **Link** or Enter to confirm a group, or **Merge** or **Delete** for consecutive editable cues. Reference cues remain read-only. Turn on **Match** if you prefer to click one line on each side in succession. **Esc** cancels a pending selection. Hover over a match to see the connection. A blue dot marks a confirmed group. Green and amber hover hints estimate overlap, and a red outline indicates no overlap. Right-click a linked cue and choose **Unlink match** to remove its group. **Unlink match** removes the link and keeps the edit. Use **Undo** to restore the previous timing, wording and group in one step.

Click an editable text or time cell to type. **Enter** commits a draft and **Shift+Enter** adds a text line. Click a reference cue to seek. Use **Swap tracks** to exchange the editable and locked roles after saving any edits. **Preview** shows the video or captions alongside the table on wide screens and expands on smaller screens.

SubLoader remembers matches locally in `cue-matches.sqlite3` beside its settings. It stores file-content fingerprints and cue indices. Reopening the same two parsed tracks restores matches even if the files have been renamed. Different dialogue or timestamps give a new identity. After inserting or removing cues, export a new editable SRT to keep the updated matches with that copy. Unlink a matched cue before splitting, merging or deleting it.

## Check the working copy

**Validate** opens findings in the preview area. Drag the divider to resize it, or use the stacked layout in a narrow window. Select **Errors**, **Warnings** or **Reading speed** and click a finding to jump to the cue. Edit the working copy while the panel stays open. Switch between **Preview** and **Validation** in the panel. Escape closes it.

## Transfer accessibility information

1. Open the translation you want to keep. Drop the captioned file into the editor as the locked reference. Check the direction in Dual and use **Swap** if needed.
2. Open **SDH → Transfer**. Choose speakers, colours, positions and italics independently. Optional settings add labels, sounds, music, language cues or reference timing. Added text stays in the source language. Use Translate separately if needed.
3. Choose **Review transfer**. Hover over a change to compare the reference, original and proposed text. Use the cue number to seek. Uncertain matches and overlapping additions start unchecked. A group with multiple speakers and no reliable correspondence needs manual matching. Missing dialogue stays blank.
4. **Apply** changes only the editable copy. Undo reverts the transfer together with its timing and link changes. Use styled ASS export for static positions and colours. Partial italics can apply to the entire matching translated cue. Animated effects and arbitrary coordinates are outside the nine supported positions.

## SDH speakers and sound descriptions

Choose **SDH** in the toolbar below the table. The preview and controls open beside it. With a video attached, check that captions are easy to read and clear of faces. Without video the same preview uses a black background. In a small window use Previous and Next to change cues. Close SDH to bring the full grid and timeline back.

![Two simultaneous speakers in the desktop editor. Yellow German and Arabic lines are on the left and cyan lines are on the right. The door sound has no Arabic counterpart.](images/editor-sdh.png)

1. **Detect** identifies common sound descriptions, music and speaker labels locally. It recognizes examples like `[Regen]` and `صوت المطر` without requiring Arabic brackets. Use **Next sound** to check each suggestion, select the correct type or choose **Reset cue**. Unrecognized descriptions may appear as dialogue. **Show**, **Dim** and **Hide** affect playback only.
2. **Speakers** lists detected names and styles. Select a cue and choose **+ Add speaker**. Type a name, click the colour swatch and pick one of nine positions. Click another cue and **Assign** to reuse the speaker. Click **Assigned** to clear the assignment. With **Preview styles in both languages** enabled, matched lines share a speaker. A missing translation stays blank. Confirm ambiguous pairs by dragging between the two cells.
3. **Cleanup** lets you remove sound descriptions, music or labels from the editable track. **Review cleanup** lists the affected cues. **Apply** makes one undoable change. Unlink a manually paired cue before removing it. **Discard** keeps the original text. The reference stays read-only.
4. To keep the layout, choose **Export → ASS**, enable **Include SDH speaker colours and positions** and optionally **Include the reference as bilingual subtitles**. For an editable SRT, choose **Review styles → Apply**, then save a new SRT copy. SRT players vary in how they treat placement tags. Speaker assignments, names and detection corrections are session settings. Closing SDH returns to the stored subtitle formatting.

**Dual** uses timing overlap and cue type to place dialogue, music and sounds on corresponding rows. Unmatched text and timestamps have empty cells opposite them. If the two tracks have entirely separate time ranges, the editor warns you and shows them in parallel for manual matching. A confirmed match takes precedence. Overlapping speakers use two rows within each timeline track. A third simultaneous cue shares the lower row.

While SDH is open, **Detect → Use dialogue for Smart Sync** excludes unlinked sound and music cues from automatic matching. Their timings follow the surrounding dialogue. Manual links are kept, and numbered pins use the full files. Review the proposed timings before applying them.

Import recognizes supported SRT colour and placement tags, static ASS/SSA primary colours and nine alignment positions. Exact pixel coordinates, fonts and animated effects are omitted. Styled ASS output saves speaker colours and positions with the dialogue. Other text styling may be lost.

## Button map

Each command below has one home. On narrow windows, the same toolbar uses icons. Hover or focus to identify the controls. Collapse the sidebar for a wider grid. [Navigation shortcuts](README.md#where-each-sidebar-button-goes) still work.

| Command | Location | Shortcut | What it does |
| --- | --- | --- | --- |
| Close | Header, left | — | Closes the file and restores the empty grid. When opened from Library this reads **Library**. Unsaved changes trigger a choice to save, stay or discard. |
| Find in cues | Header, document search icon | Ctrl+F | Searches dialogue in both columns in Dual mode. The Edited filter follows the working copy. Close the filter to clear both. |
| Dual | Toolbar | Ctrl+D | Toggle the four-column editor and matching controls. Hiding the reference preserves the track and its matches. |
| Undo | Header, right | Ctrl+Z | Reverses the latest document change, including a complete sync or cleanup. |
| Redo | Header, right | Ctrl+Y | Restores an undone document change. |
| Export | Header, right | Ctrl+S | Writes a new file. Choose SRT, WebVTT, ASS or SSA and optionally include the reference, choose the top language and UTF-8 with or without BOM. |
| Open | Toolbar | Ctrl+O | Replaces the working file, manages the locked reference or attaches local audio or video. |
| Timing | Sync submenu | — | Adjust delay or speed, preview clipping at zero and inspect timing across tracks. |
| Encoding | Open → Import settings | — | Choose input encodings, check an original SRT for errors or convert a source file to UTF-8. |
| Validate | Toolbar | — | Filter issues beside the grid and jump to a cue. |
| Sync | Toolbar | — | Reveal timing and reference tools, including Smart Sync in Dual. |
| Edit | Toolbar | — | Reveal Text, Split, Merge, Link, Unlink, Select +, Insert and Delete in a compact context toolbar. |
| Review | Toolbar when unresolved automatic suggestions are available outside Sync | — | Open the remaining Smart Sync review. |
| SDH | Toolbar | — | Detect sound cues, assign speaker colours and positions, transfer accessibility details and review optional cleanup. |
| Translate | Toolbar | Ctrl+4 | Translate the current working copy. A second track enables translation-assisted timing. |
| Preview | Toolbar | — | Show or hide the preview. Narrow windows can expand it above the transport. |
| Find subtitles | More | — | Opens provider search. Return with Ctrl+3 and use **Open** to select a downloaded reference. |
| Clean | More | — | Previews whitespace cleanup, duplicate removal and optional sorting, styling removal or whole bracketed lines. |
| Split | Edit | Ctrl+Enter | Divides the cue at the text cursor and playhead. Without a usable position, it looks for a central word break and uses the time midpoint. |
| Merge | Edit | — | Joins two or more selected consecutive editable cues; keeps the outer timing boundaries. Use Export to combine languages. |
| More | Toolbar | — | Contains cleanup, subtitle properties, advanced comparison and pane visibility. |

While typing, the text field handles its own undo and redo. **Space** toggles playback outside text fields. **Esc** dismisses an open panel, exits the expanded preview or clears the cue filter.

## Timing controls

| Control | Scope | Result |
| --- | --- | --- |
| Smart Sync | Entire editable track | Uses local timing patterns, a dictionary and sentence boundaries. Matches take both reference timestamps. Review splits, merges and unpaired lines. Optional local Qwen3 is off by default. |
| −100 ms / +100 ms | Current cue | Moves both boundaries by 0.1 seconds. Moving before zero or crossing a neighbour's start is blocked. |
| Speed factor / Delay | Entire editable track | **Preview manual timing** multiplies each timestamp and adds the delay. A factor of 0.97 with +2000 ms maps 10 seconds to 11.7 seconds. |
| Allow timing changes after cuts | Automatic timing | Accounts for sections with different offsets. Optional pins use reference cue number = editable cue number, such as `12=15, 30=34`. |
| Apply Sync / Discard | Proposed sync or cleanup | Reviews changed positions before committing a single undoable operation. **Stop waiting** ignores a pending result. |

[Smart Sync](smart-sync.md) explains when to use a fixed delay, drift, cuts or explicit anchors. Timing corrections preserve dialogue. Check uncertain matches by listening.

## Cue list and preview

| Control | Action |
| --- | --- |
| Row or editable block | Select and seek. Valid drafts are committed on change of cue. Invalid drafts stay open. Dual suggests pairs by timing and cue type. Confirm the wording before using a pair to sync. |
| Pane dividers | Drag to adjust the relative widths or preview height. Small windows have a cue list and editor switch in the header. |
| Preview corners | Expand the preview within the window. Keep transport controls available. |
| Bold, italic, underline, color | Style the selection or the whole cue when nothing is selected. |
| Left, center, right | Set horizontal alignment. |
| Clear formatting | Remove supported styling from the text. |
| Start / End | Edit times as HH:MM:SS,mmm. The duration is calculated automatically. |

## Timeline and playback

| Control or gesture | Action |
| --- | --- |
| Previous / Next | Select the preceding or following cue on the focused track. |
| Back / Forward | Seek by five seconds. |
| Play / Pause | Advance or hold the same clock used by the list, captions and media. |
| Stop | Pause and return to the beginning. |
| Loop | Repeat the selected cue. |
| Progress bar | Seek across the full duration, even when zoomed in. |
| Speaker / volume | Mute, restore or change the volume of local audio. |
| Magnet | Snap edits to reference boundaries. Hold Shift to bypass snapping for a drag. |
| Minus / Fit / Plus | Zoom out, fit all cues or zoom in. Alt+wheel or pinch also zooms. |
| Ruler and lanes | Click to seek. Scroll to move the visible time range. Drag a blue block to move it, or drag an edge to resize. Releasing commits one edit. |

## Other actions and safeguards

- **Open** can select a downloaded reference, detach a reference, or attach and detach media. Use the two track selectors in the Dual toolbar to replace either file and the arrows between them to swap tracks. Save the editable track before swapping or replacing it.
- **Edit** can insert a cue at the playhead in a gap or delete selected consecutive editable cues. **More** can revert a changed cue to its saved version. Revert is hidden after structural edits that make row identities ambiguous. Use Undo in that case.
- **Translate** opens a panel over the current editor. Check the first cue and approve the selected engine before starting. With one file, **Open translation in Dual** turns the translation into a new editable track beside the locked original. Save pending source edits first. With two files, translate the editable track into the reference language and choose **Preview translation-based sync**. SubLoader compares the translated lines to the reference and proposes new times for the original editable track. It keeps both original texts, honors manual matches and declines weak evidence. Check the preview and choose **Apply Sync** or **Discard**.
- **Show only the cue list**, **Hide preview** and **Hide text editor** adjust the workspace. The transport remains available.
- **Save a copy** never overwrites an existing file. A single-track SRT copy becomes the saved baseline. Other formats and bilingual exports leave any unsaved working edits open. SRT style and placement support varies by player. WebVTT and SSA exports keep dialogue and timing. ASS can also carry SDH speaker styling. ASS and SSA have centisecond precision.

## Media setup

Without media, the subtitle clock and black preview work offline. For video and waveforms, install **ffmpeg** and **ffprobe**. For audio playback also install **ffplay**. SubLoader looks beside the executable and in PATH. These optional programs are not installed by SubLoader. Audio-only files use the same black caption preview. Without a waveform the blue label shows the time relative to the selected cue’s start. Media playback is for review. It does not infer dialogue or automatically align captions to speech.

## Redundancy checks

- One Export action handles single and bilingual output. A save prompt appears only when leaving with changes.
- The toolbar owns file utilities. Advanced timing can export an independent SRT preview of the open tracks.
- Empty, single and Dual share a command registry and playback controls.
- Automated tests compare the command table to the command registry, check unique shortcuts and inspect rendered controls at seven widths. Separate tests exercise cue edits, locked references, navigation and playback gestures.
