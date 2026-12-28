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

Open [Dual subtitles](user-flows.md#combine-two-tracks) with Ctrl+7. Once both SRTs are selected, the preview starts automatically.

| Action | What changes | How to recover |
| --- | --- | --- |
| One track only | Shows every interval with just one track, 32 per page. Exports still include both tracks in full. | Select the filter again. |
| Timing reference | Keeps the selected file fixed for playback, export and browser review. | Choose the other file to recalculate. |
| More tools | Opens browser review, dialogue comparison and translation actions. | Return to **Compare** for the main preview. |
| Preview shift | Applies the suggested delay or advance to the other track in the preview and subsequent exports. | Choose **Undo shift** before exporting to restore the previous timing. |
| Swap tracks | Reverses display order while keeping the same reference file. | Swap again. To change only the screen positions, choose **ASS · reversed**. |
| Options | Changes tolerance or encoding. | Choose **Return to preview** to apply the new settings. Use zero tolerance and leave shifts off for original timing. |

## Subtitle tools

Open **Tools** with Ctrl+3. Use **Dual subtitles** with Ctrl+7 for a two-language merge.

| Tool | What to do | Result |
| --- | --- | --- |
| Timing | Set the signed offset in milliseconds and generate a preview. | Positive delays the text. A negative shift can clip or remove cues before zero. |
| Encoding | Select the source encoding if automatic Unicode detection fails. | Save UTF-8 while retaining timing and numbering. |
| Editor | **Load subtitle** → find a cue with Ctrl+F → edit text or times. | **Apply** updates the working copy. Ctrl+S opens **Save a copy**. |
| Format | Choose a target format and preview the conversion. | Dialogue and timing are converted. Styling and placement can be lost. |
| Cleaning | Choose trimming, exact duplicate removal or sorting. | Repeated dialogue with different timing remains. |
| Validation | Select **Validate subtitle**. | Read the issues by block and line. The input stays unchanged. |
| Sync | Provide a correctly timed reference with the same dialogue and edition. Enable drift correction only if needed. | Estimates timing from matching dialogue. Use a same-language reference. |

Valid edits carry over when you select another cue or save. Fix invalid times or choose **Revert cue** to restore that cue. Use **Undo** and **Redo** to review changes. When closing with unsaved edits, choose **Return to editor** to continue.

## Local files and translation

- **Library** — [open downloaded files by title, episode or language](user-flows.md#reopen-a-saved-episode).
- **Settings → Offline search** — browse for the index and archive or use **Scan database folder…** and select detected files. Clearing a selection forgets the path. **Download and verify…** needs a direct HTTPS database URL and an independently obtained SHA-256 digest.
- **Extensions → Save browser extension ZIP…** — [install browser subtitles](browser.md) separately in Edge or Chrome.
- **Extensions** — **Scan local extensions** lists packages. **Test worker…** asks before launching the executable for a protocol check. Workers can access files with your user permissions. Only run a worker you trust.
- **Translate** — choose [Ollama](user-flows.md#local-models) or **Extension worker**, select an SRT and check the language route. **Find installed workers** lists valid packages. Authorize the selected engine before starting. **Keep original dialogue** produces bilingual SRT output. **Save translated SRT…** writes a new file. No translation engine or model is bundled. See [supported routes](../README.md#extensions-and-offline-translation).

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
