# Buttons and recovery

[Handbook](README.md) · [Search and dual subtitle flows](user-flows.md)

## Search results

| Action | What changes | How to recover |
| --- | --- | --- |
| Open video, drop area or Ctrl+O | Opens one local video for [filename matching](user-flows.md#match-a-video). Dropping one file on Search does the same. | Check or edit the fields. Use Back to return to title search. |
| Standalone search icon / Enter | Submit the title. All search controls share one toolbar at normal window sizes. | Type a different title or choose a different media type. |
| Poster preferences (sliders) | Available while posters are displayed. Order by catalog rank (popularity for popular titles, relevance for text searches), release year in either direction, or name; filter by available year/genre or switch to list view. The order is remembered. | Select catalog order or clear the filters; no new request is needed. |
| Popular titles | Load automatically on the empty Search page only when online access, poster search and an online subtitle source are enabled. The drop area is beside the gallery on wide windows; title searches use the full width. | Close the gallery or disable poster search in Settings. A failed or dismissed gallery waits for an explicit retry. |
| Back arrow | Returns to the gallery or direct search. Late replies cannot replace the restored screen. | Use Ctrl+F on Search to edit the title. |
| Globe / language icon | Changes the requested languages. At least one stays selected. | In results, use the pencil to edit the selection. Closing a changed selection requests fresh results. |
| Language count | Filters the existing rows to one language. | Choose the same count again to show all languages and see possible pairs. |
| Title type icon / source menu | Before search, choose all titles, movies or series, and the sources to query. In results the source filter narrows returned matches. | Select **All sources** where offered. Go back to query an additional source. |
| Season and episode | Narrows the returned TV matches. Changing season clears the episode choice. | Use **Find another episode** for a separate lookup. |
| Filter releases | Narrows the current list locally. | Clear the field. Check the source, language and episode filters too. |
| Save or Save 2 and review | Uses the default destination or prompts for a folder. A pair shares one destination. | Check the status for the failed language before retrying. Completed files stay on disk. |

## Downloads

Open Downloads with Ctrl+8. Pause stops the queue after the current item. Cancel queue moves unfinished jobs to the retry list for this session. Clear history keeps saved files. Use Episode pairs to review matching SRTs across season packs.

## Dual mode

Press Ctrl+7 to open [Dual in Editor](user-flows.md#combine-two-tracks), or drop two subtitle files onto the grid. The editable track is on the left, the locked reference on the right. Start and end times sit at the outside edges.

| Action | What changes | How to recover |
| --- | --- | --- |
| Dual (Ctrl+D) | Shows or hides the second track and matching controls. | Toggle again to restore the same tracks and matches. |
| Swap tracks | Exchanges the editable and locked roles. | Save unsaved edits as an SRT copy before swapping. Swap again to reverse the roles. |
| Drag between text cells | Links two cues and copies the locked start and end times to the editable cue. | **Undo** restores both timestamps and the previous link. **Unlink match** keeps the timing. |
| Ctrl+click | Select consecutive cues in both columns. Release Ctrl to copy intervals and split or merge the editable lines when possible. | Press Escape to cancel a selection. Confirmed groups must follow dialogue order. |
| Match | Lets you click a cue on each side in succession. | Turn it off to resume inline editing. Enter accepts an edit. Shift+Enter adds a line. |
| Smart Sync | Previews both timestamps and groups. **Include group** accepts an uncertain suggestion. | **Discard** leaves timing alone. **Apply Sync** changes the working copy and can be undone. |

## Subtitle tools

Press Ctrl+3 and choose **Open subtitles** or drop a file. The toolbar is below the grid, above the timeline. Ctrl+F finds cues. Use **Undo** and **Redo** to review changes.

| Tool | What to do | Result |
| --- | --- | --- |
| Timing | Set a speed factor and signed delay, then select **Preview manual timing**. | The factor applies first. Positive delay moves text later. For negative delays, **Preview delay with clipping** ignores speed, clips starts to zero and lists cues that would disappear. With matches or cue pairs, reduce the delay to keep all cues. |
| Encoding | Set source and reference encodings before opening the files. **Check original SRT** checks the selected file on disk. | **Save UTF-8 copy…** keeps original numbering, timestamps and line endings. Use Export for editor changes. |
| Format or Export (Ctrl+S) | Choose SRT, VTT, ASS or SSA and **Save a copy…**. In Dual, optionally include the reference. | A single-track SRT becomes the saved working copy. Bilingual and other-format exports leave the current edits open. Non-SRT outputs use plain text and timing. |
| Validate | Select a finding to jump to the cue. | Checks the editable working copy, including valid drafts. Fix any incomplete draft first. |
| Sync | In single mode, add a reference or show an existing one in Dual. | In Dual, **Smart Sync** previews adjustments. **Timing → Advanced timing and SRT export…** tests alternative methods on the open tracks and exports a separate SRT. |
| More → Clean | Select trimming, duplicate removal or sorting and choose **Preview cleanup**. | Check the proposed changes before applying them. |
| More → Advanced file comparison and export… | Choose saved SRTs for [comparison and placement](user-flows.md#timing-and-placement). | **Back to Editor** returns to the grid. Save a working SRT first to compare your latest edits. |

## Local files and translation

- **Library** — [open downloaded files by title, episode or language](user-flows.md#reopen-a-saved-episode).
- **Settings → Offline search** — browse for the index and archive or use **Scan database folder…** and select detected files. Clearing a selection forgets the path. **Download and verify…** needs a direct HTTPS database URL and an independently obtained SHA-256 digest.
- **Extensions → Save browser extension ZIP…** — [install browser subtitles](browser.md) separately in Edge or Chrome.
- **Extensions** — **Scan local extensions** lists packages. **Test worker…** asks before launching the executable for a protocol check. Workers can access files with your user permissions. Only run a worker you trust.
- **Translate** (Ctrl+4) opens a dialog with the current working copy. With no file open, choose **Select SRT…**. Clear an earlier preview and reopen Translate to include later edits.
- Choose [Ollama](user-flows.md#local-models) or **Extension worker** and check the language route. **Find installed workers** lists valid packages. Authorize the selected engine before starting. **Keep original dialogue** produces bilingual SRT output. **Save translated copy…** writes a new file. **Open translation in Dual** puts the translation beside the original. With an existing reference, **Preview translation-based sync** uses the translation to align both original texts. No translation engine or model is bundled. See [supported routes](../README.md#extensions-and-offline-translation).

## Settings

| Page | Controls |
| --- | --- |
| General | Group subtitle results by season and episode. |
| Appearance | Choose System, Light or Dark, Mica Alt and Standard, Touch or Compact controls. |
| Providers | Enable online search, toggle [Show posters](../POSTERS.md), enter provider keys and save credentials. |
| Downloads | Extract archives, choose a default folder or ask every time. |
| Offline search | Select or verify a local database index and archive for Search. |
| Advanced | Read privacy and network information. |
| About | Choose Stable or Development. **Check for updates** checks now. **Check GitHub at startup** offers a launch notice. **Automatic updates** downloads, verifies, installs and reopens the app. **Later** postpones installation for this session. [Update guide](update-distribution.md). |
