# SubLoader desktop editor

Open **Editor** with **Ctrl+3**. Start with the subtitle you want to edit. For a German translation with reliable Arabic timing, open German first. In **Open**, choose **Add timing reference** and select Arabic. The blue track is editable. The green track stays locked. Changing the reference never rewrites its text or timing.

![SubLoader editing German with a locked Arabic reference, the Sync controls exposed and no video attached](images/editor.png)

This example uses the [German](samples/endings.de.srt) and [Arabic](samples/endings.ar.srt) samples after matching the recurring end times. The last line has no Arabic equivalent. An empty cell or dash means there is no overlap.

## Button map

Each command below has one home. On narrow windows, the same toolbar uses icons. Hover or focus to identify the controls. The sidebar is hidden while editing. [Navigation shortcuts](README.md#where-each-sidebar-button-goes) still work.

| Command | Location | Shortcut | What it does |
| --- | --- | --- | --- |
| Close | Header, left | — | Returns to the editor start screen. When opened from Library this reads **Library**. Unsaved changes trigger a choice to save, stay or discard. |
| Find in cues | Header, document search icon | Ctrl+F | Filters the open track by text or edited cues. Close the filter to clear both. |
| Undo | Header, right | Ctrl+Z | Reverses the latest document change, including a complete sync or cleanup. |
| Redo | Header, right | Ctrl+Y | Restores an undone document change. |
| Export | Header, right | Ctrl+S | Writes a new file. Choose SRT, WebVTT, ASS or SSA and optionally include the reference. |
| Open | Toolbar | Ctrl+O | Replaces the working file, manages the locked reference or attaches local audio or video. |
| Find subtitles | Toolbar | — | Opens provider search. Return with Ctrl+3 and use **Open** to select a downloaded reference. |
| Sync | Toolbar | — | Expands timing controls. Use the sliders icon for speed, delay, cuts, pins and optional model fallback. Small windows show one panel. |
| Clean | Toolbar | — | Previews whitespace cleanup, duplicate removal and optional sorting, styling removal or whole bracketed lines. |
| Split | Toolbar | — | Divides the cue at the text cursor and playhead. Without a usable position, it looks for a central word break and uses the time midpoint. |
| Merge | Toolbar | — | Joins the selected cue and the following cue on this track. Use Export to combine languages. |
| More | Toolbar | — | Contains cue operations, secondary workflows and pane visibility. |

While typing, the text field handles its own undo and redo. **Space** toggles playback outside text fields. **Esc** dismisses an open panel, exits the expanded preview or clears the cue filter.

## Timing controls

| Control | Scope | Result |
| --- | --- | --- |
| Auto | Entire editable track | Tries timing patterns and lightweight matching. Adjusts recurring end differences unless disabled. Optional local Qwen3 is off by default. |
| −100 ms / +100 ms | Current cue | Moves both boundaries by 0.1 seconds. Moving before zero or crossing a neighbour's start is blocked. |
| Speed factor / Delay | Entire editable track | **Preview manual timing** multiplies each timestamp and adds the delay. A factor of 0.97 with +2000 ms maps 10 seconds to 11.7 seconds. |
| Allow timing changes after cuts | Automatic timing | Accounts for sections with different offsets. Optional pins use reference cue number = editable cue number, such as `12=15, 30=34`. |
| Apply / Discard | Proposed sync or cleanup | Reviews changed positions before committing a single undoable operation. **Stop waiting** ignores a pending result. |

[Smart Sync](smart-sync.md) explains when to use a fixed delay, drift, cuts or explicit anchors. Timing corrections preserve dialogue. Check uncertain matches by listening.

## Cue list and preview

| Control | Action |
| --- | --- |
| Row or editable block | Select and seek. Valid drafts are committed on change of cue. Invalid drafts stay open. The list shows the reference with the greatest time overlap. |
| Pane dividers | Drag to adjust the relative widths or preview height. Small windows have a cue list and editor switch in the header. |
| Preview corners | Expand the preview within the window. Keep transport controls available. |
| Bold, italic, underline, color | Style the selection or the whole cue when nothing is selected. |
| Left, center, right | Set horizontal alignment. |
| Clear formatting | Remove supported styling from the text. |
| Start / End | Edit times as HH:MM:SS,mmm. The duration is calculated automatically. |

## Timeline and playback

| Control or gesture | Action |
| --- | --- |
| Previous / Next | Select the preceding or following cue. |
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

- **Open** can select a downloaded reference, replace or detach a reference, swap tracks, or attach and detach media. Save the editable track before swapping or replacing it.
- **More** can insert a cue in a gap, delete a cue, or revert a changed cue to its saved version. Revert is hidden after structural edits that make row identities ambiguous. Use Undo in that case.
- **Translate working copy** sends the current text to the translation page for review. Each new copy requires approval before an engine runs. **Dual subtitles** and **File utilities** operate on separate inputs. Ctrl+3 returns to the editor.
- **Show only the cue list**, **Hide preview** and **Hide text editor** adjust the workspace. The transport remains available.
- **Save a copy** never overwrites an existing file. A single-track SRT copy becomes the saved baseline. Other formats and bilingual exports leave any unsaved working edits open. SRT style and placement support varies by player. Conversion of VTT, ASS and SSA keeps plain dialogue and timing. ASS and SSA have centisecond precision.

## Media setup

Without media, the subtitle clock and black preview work offline. For video and waveforms, install **ffmpeg** and **ffprobe**. For audio playback also install **ffplay**. SubLoader looks beside the executable and in PATH. These optional programs are not installed by SubLoader. Audio-only files use the same black caption preview. Without a waveform the blue label shows the time relative to the selected cue’s start. Media playback is for review. It does not infer dialogue or automatically align captions to speech.

## Redundancy checks

- One Export action handles single and bilingual output. A save prompt appears only when leaving with changes.
- The toolbar owns cleanup. The former standalone Cleaning tab is removed. File utilities retain direct file conversion, encoding, validation, clipping shifts and advanced timing review.
- Translation and Dual subtitles are nested destinations with retained shortcuts. The focused editor has one transport and one formatting toolbar.
- Automated tests compare the command table to the command registry, check unique shortcuts and inspect rendered controls at seven widths. Separate tests exercise cue edits, locked references, navigation and playback gestures.
