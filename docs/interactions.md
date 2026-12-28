# Buttons and recovery

[Handbook](README.md) · [Search and dual subtitle flows](user-flows.md)

## Search results

| Action | What changes | How to recover |
| --- | --- | --- |
| Choose video or Ctrl+O | Opens one local video for [filename matching](user-flows.md#match-a-video). Dropping one file on Search does the same. | Check or edit the fields. Use Back to return to title search. |
| Back arrow | Returns to the gallery or direct search. Late replies cannot replace the restored screen. | Use Ctrl+F on Search to edit the title. |
| Language chip | Changes the requested languages. At least one stays selected. | In results, use the pencil to edit the selection. Closing a changed selection requests fresh results. |
| Language count | Filters the existing rows to one language. | Choose the same count again to show all languages and see possible pairs. |
| Source selector | Before search it chooses sources to query. In results it filters sources that returned matches. | Select **All sources** where offered. Go back to query an additional source. |
| Season and episode | Narrows the returned TV matches. Changing season clears the episode choice. | Use **Find another episode** for a separate lookup. |
| Filter releases | Narrows the current list locally. | Clear the field. Check the source, language and episode filters too. |
| Save or Save 2 and review | Uses the default destination or prompts for a folder. A pair shares one destination. | Check the status for the failed language before retrying. Completed files stay on disk. |

## Downloads

Open Downloads with Ctrl+8. Pause stops the queue after the current item. Cancel queue moves unfinished jobs to the retry list for this session. Clear history keeps saved files. Use Episode pairs to review matching SRTs across season packs.

## Dual subtitles

Choose **Editor → [Dual subtitles](user-flows.md#combine-two-tracks)** or press Ctrl+7. While editing, choose **More → Dual subtitles**. Once both SRTs are selected, the preview starts automatically.

| Action | What changes | How to recover |
| --- | --- | --- |
| One track only | Shows every interval with just one track, 32 per page. Exports still include both tracks in full. | Select the filter again. |
| Timing reference | Keeps the selected file fixed for playback, export and browser review. | Choose the other file to recalculate. |
| Edit in timeline | Opens the current preview in the [editor](editor-buttons.md) with the timing reference locked. | Choose **More → Dual subtitles** to revisit the original review. |
| More tools | Opens browser review, dialogue comparison and translation actions. | Return to **Compare** for the main preview. |
| Preview shift | Applies the suggested delay or advance to the other track in the preview and subsequent exports. | Choose **Undo shift** before exporting to restore the previous timing. |
| Swap tracks | Reverses display order while keeping the same reference file. | Swap again. To change only the screen positions, choose **ASS · reversed**. |
| Options | Changes tolerance or encoding. | Choose **Return to preview** to apply the new settings. Use zero tolerance and leave shifts off for original timing. |

## Subtitle tools

Press Ctrl+3 and choose **Open subtitle…**. In the [editor](editor-buttons.md), use Ctrl+F to find a cue. Valid text and timing edits carry over when you select another cue or save. Fix invalid times before continuing. Use **Undo** and **Redo** to review changes. Ctrl+S opens **Export**. Choose **Save a copy…** and a new filename.

Choose **Clean → Preview cleanup** to review trimming, duplicate removal or sorting before applying changes to the working copy.

For the tools below, choose **Editor → File utilities** or **More → File utilities** while editing. These tools read files you select separately.

| Tool | What to do | Result |
| --- | --- | --- |
| Timing | Set the signed offset in milliseconds and generate a preview. | Positive delays the text. A negative shift can clip or remove cues before zero. |
| Encoding | Select the source encoding if automatic Unicode detection fails. | Save UTF-8 while retaining timing and numbering. |
| Format | Choose a target format and preview the conversion. | Dialogue and timing are converted. Styling and placement can be lost. |
| Validation | Select **Validate subtitle**. | Read the issues by block and line. The input stays unchanged. |
| Sync | Use a same-language reference or enable [Sync two tracks · any language](smart-sync.md#use-it-on-desktop) and mark the track with correct timing. | Preview the correction before saving a new SRT. |

## Local files and translation

- **Library** — [open downloaded files by title, episode or language](user-flows.md#reopen-a-saved-episode).
- **Settings → Offline search** — browse for the index and archive or use **Scan database folder…** and select detected files. Clearing a selection forgets the path. **Download and verify…** needs a direct HTTPS database URL and an independently obtained SHA-256 digest.
- **Extensions → Save browser extension ZIP…** — [install browser subtitles](browser.md) separately in Edge or Chrome.
- **Extensions** — **Scan local extensions** lists packages. **Test worker…** asks before launching the executable for a protocol check. Workers can access files with your user permissions. Only run a worker you trust.
- **Editor → Translation** (Ctrl+4) — select an SRT. To include unsaved edits, choose **More → Translate working copy** in the editor. Repeat this step after further edits.
- Choose [Ollama](user-flows.md#local-models) or **Extension worker** and check the language route. **Find installed workers** lists valid packages. Authorize the selected engine before starting. **Keep original dialogue** produces bilingual SRT output. **Save translated copy…** writes a new file. No translation engine or model is bundled. See [supported routes](../README.md#extensions-and-offline-translation).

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
