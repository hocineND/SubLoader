# SubLoader desktop editor

Open **Editor** with **Ctrl+3**. Start with the subtitle you want to edit. Click **Dual** or press **Ctrl+D** to reveal the track selectors, **Match**, **Preview**, timing settings and **Smart Sync**. Choosing a reference from **Open** also enters Dual mode. A second click on **Dual** hides the reference and restores the single-track workspace without removing your matches.

## Match lines in Dual mode

1. Open [spark.de.srt](samples/spark.de.srt). Select **Dual** and use **Choose reference** to load [spark.ar.srt](samples/spark.ar.srt). The blue German track is editable. The green Arabic track is locked. The two outer columns show start above end.
2. Drag **Warte kurz.** from German row 1 onto **انتظر لحظة.** in Arabic row 2. Release the mouse to connect them. The first Arabic cue describes laughter. Each column keeps its own file order.
3. For a group, hold **Ctrl**, click **Komm mal her!** and **Schau mal!** on the left and **تعال هنا وانظر!** on the right. Release **Ctrl**. A group can contain several consecutive cues on either side. Match groups in dialogue order so their connecting lines do not cross.
4. Choose **Smart Sync**. Check the original and proposed times. The first German cue should move from 11.000 to 13.000 seconds. **Discard** keeps the original times. **Apply Sync** accepts the whole correction as one undoable change.
5. Choose **Export → Save a copy**. For a German-only SRT, leave bilingual export unchecked.

![A temporary arrow connects Warte kurz to the second Arabic row while both original timelines remain visible](images/editor.png)

Drag and Ctrl-click work immediately. Turn on **Match** if you prefer to click one line on each side in succession. **Esc** cancels a pending selection. Hover over a match to see the connection. A blue dot marks a confirmed group. Green and amber hover hints estimate overlap, and a red outline indicates no overlap. Right-click a linked cue and choose **Unlink match** to remove its group. Undo and Redo also work on matches.

Click an editable text or time cell to type. **Enter** commits a draft and **Shift+Enter** adds a text line. Click a reference cue to seek. Use **Swap tracks** to exchange the editable and locked roles after saving any edits. **Preview** shows the video or captions alongside the table on wide screens and expands on smaller screens.

SubLoader remembers matches locally in `cue-matches.sqlite3` beside its settings. It stores file-content fingerprints and cue indices. Reopening the same two parsed tracks restores matches even if the files have been renamed. Different dialogue or timestamps give a new identity. After inserting or removing cues, export a new editable SRT to keep the updated matches with that copy. Unlink a matched cue before splitting, merging or deleting it.

## Button map

Each command below has one home. On narrow windows, the same toolbar uses icons. Hover or focus to identify the controls. The sidebar is hidden while editing. [Navigation shortcuts](README.md#where-each-sidebar-button-goes) still work.

| Command | Location | Shortcut | What it does |
| --- | --- | --- | --- |
| Close | Header, left | — | Returns to the editor start screen. When opened from Library this reads **Library**. Unsaved changes trigger a choice to save, stay or discard. |
| Find in cues | Header, document search icon | Ctrl+F | Searches dialogue in both columns in Dual mode. The Edited filter follows the working copy. Close the filter to clear both. |
| Dual | Header | Ctrl+D | Toggle the four-column editor and matching controls. Hiding the reference preserves the track and its matches. |
| Undo | Header, right | Ctrl+Z | Reverses the latest document change, including a complete sync or cleanup. |
| Redo | Header, right | Ctrl+Y | Restores an undone document change. |
| Export | Header, right | Ctrl+S | Writes a new file. Choose SRT, WebVTT, ASS or SSA and optionally include the reference. |
| Open | Toolbar | Ctrl+O | Replaces the working file, manages the locked reference or attaches local audio or video. |
| Find subtitles | Toolbar | — | Opens provider search. Return with Ctrl+3 and use **Open** to select a downloaded reference. |
| Sync | Toolbar | — | In Single mode, nudge a cue or adjust speed and delay. In Dual mode use the sliders beside Smart Sync for timing settings and optional model fallback. |
| Clean | Toolbar | — | Previews whitespace cleanup, duplicate removal and optional sorting, styling removal or whole bracketed lines. |
| Split | Toolbar | — | Divides the cue at the text cursor and playhead. Without a usable position, it looks for a central word break and uses the time midpoint. |
| Merge | Toolbar | — | Joins the selected cue and the following cue on this track. Use Export to combine languages. |
| More | Toolbar | — | Contains cue operations, secondary workflows and pane visibility. |

While typing, the text field handles its own undo and redo. **Space** toggles playback outside text fields. **Esc** dismisses an open panel, exits the expanded preview or clears the cue filter.

## Timing controls

| Control | Scope | Result |
| --- | --- | --- |
| Smart Sync | Entire editable track | Tries timing patterns and lightweight matching. Adjusts recurring end differences unless disabled. Optional local Qwen3 is off by default. |
| −100 ms / +100 ms | Current cue | Moves both boundaries by 0.1 seconds. Moving before zero or crossing a neighbour's start is blocked. |
| Speed factor / Delay | Entire editable track | **Preview manual timing** multiplies each timestamp and adds the delay. A factor of 0.97 with +2000 ms maps 10 seconds to 11.7 seconds. |
| Allow timing changes after cuts | Automatic timing | Accounts for sections with different offsets. Optional pins use reference cue number = editable cue number, such as `12=15, 30=34`. |
| Apply Sync / Discard | Proposed sync or cleanup | Reviews changed positions before committing a single undoable operation. **Stop waiting** ignores a pending result. |

[Smart Sync](smart-sync.md) explains when to use a fixed delay, drift, cuts or explicit anchors. Timing corrections preserve dialogue. Check uncertain matches by listening.

## Cue list and preview

| Control | Action |
| --- | --- |
| Row or editable block | Select and seek. Valid drafts are committed on change of cue. Invalid drafts stay open. A row in Dual mode can contain two unrelated lines until matched. |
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
- **More** can insert a cue in a gap, delete a cue, or revert a changed cue to its saved version. Revert is hidden after structural edits that make row identities ambiguous. Use Undo in that case.
- **Translate working copy** sends the current text to the translation page for review. Each new copy requires approval before an engine runs. **Bilingual export tools** and **File utilities** operate on separate inputs. Ctrl+3 returns to the editor.
- **Show only the cue list**, **Hide preview** and **Hide text editor** adjust the workspace. The transport remains available.
- **Save a copy** never overwrites an existing file. A single-track SRT copy becomes the saved baseline. Other formats and bilingual exports leave any unsaved working edits open. SRT style and placement support varies by player. Conversion of VTT, ASS and SSA keeps plain dialogue and timing. ASS and SSA have centisecond precision.

## Media setup

Without media, the subtitle clock and black preview work offline. For video and waveforms, install **ffmpeg** and **ffprobe**. For audio playback also install **ffplay**. SubLoader looks beside the executable and in PATH. These optional programs are not installed by SubLoader. Audio-only files use the same black caption preview. Without a waveform the blue label shows the time relative to the selected cue’s start. Media playback is for review. It does not infer dialogue or automatically align captions to speech.

## Redundancy checks

- One Export action handles single and bilingual output. A save prompt appears only when leaving with changes.
- The toolbar owns cleanup. The former standalone Cleaning tab is removed. File utilities retain direct file conversion, encoding, validation, clipping shifts and advanced timing review.
- Translation and Dual subtitles are nested destinations with retained shortcuts. The focused editor has one transport and one formatting toolbar.
- Automated tests compare the command table to the command registry, check unique shortcuts and inspect rendered controls at seven widths. Separate tests exercise cue edits, locked references, navigation and playback gestures.
