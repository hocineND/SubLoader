# From title to subtitles

[Handbook](README.md) · [Button reference](interactions.md)

## Find a movie or an episode

In **Settings → Providers**, optionally choose a folder containing files like `Sky.S02E03.ar.srt`. Local files can be previewed and paired without copying. For SubSource enter your own key. Results show the ranking evidence, including year, episode and shared release names. An IMDb lookup describes the query and does not guarantee that the release is correct.

Type a title and press **Enter**. Leave **All** selected to see both movies and TV series. With several sources configured, **All sources** includes each available one. A single configured source needs no menu.

```mermaid
flowchart TD
    Start["Submit title"] --> Ready{"Source configured?"}
    Ready -->|No| Setup["Settings → Providers or Offline search"]
    Setup --> Start
    Ready -->|Yes| Gallery{"Catalog matches?"}
    Gallery -->|Yes| Choose["Poster grid or title list"]
    Gallery -->|Offline, disabled or empty| Direct["Search by text"]
    Choose -->|Skip gallery| Direct
    Choose -->|Select movie| Results["Subtitle results"]
    Choose -->|Select series| TV["Season and episode filters"]
    Direct -->|TV series| TV
    Direct -->|Movies or All| Results
    TV -->|In results| Results
    TV -->|Missing episode| More["Find another episode"]
    More --> Results
    Results -->|One release| Save["Save"]
    Results -->|Unique matching pair| Both["Save 2 and review"]
```

- **Subtitle languages** — open the square badges to choose languages by name. The badges use two-letter ISO 639-1 codes such as **DE** for German and **AR** for Arabic. A **+2** means two more languages are selected. Keep at least one selected and choose **Done**.
- **Filter by language** — when several languages are selected, choose a badge with a result count to show that language. Choose it again to see all languages. Hover over a badge to read the name.
- **Same title, different years** — filter the gallery by year and check the media type. Click the artwork or caption once to load subtitles. The back arrow restores the gallery, year and view. **Search by text** skips the gallery for this query.
- **Missing episode** — only seasons and episodes found in the returned rows appear. Providers may limit results. For a TV series, choose the magnifying glass beside the season and episode menus (**Find another episode**), enter a season and optionally an episode, then choose **Find subtitles**. Clear the request with × to search the whole series again.
- **Offline search** — an index supplies matches. Saving one also requires its matching archive. For a direct search, choose **TV series** to get the episode controls.

With catalog metadata, a movie saves under `Title (Year)/`. Episode 3 of season 2 saves under `Title (Year)/Season 02/S02E03/`. Without a known year the year is omitted. When a listing conflicts with the filename, review the episode before accepting a destination.

## Match a video

1. Open **Search** and drop one video, click **Choose video** or press **Ctrl+O**. The app reads the filename and checks the file type. It does not open the video stream, upload a video or scan its folder. Only the subtitle sources configured in Settings are searched.
2. Check the title, type and year. For TV, check the season and episode. For example, `North.S02E03.1080p.WEB-DL-Atlas.mkv` selects episode 3 of season 2. Season zero is for specials. For packs or multi-episode files, search by title instead.
3. Choose exactly two languages for pairing, such as **DE** and **AR**. Press **Enter** or choose **Find subtitles**. This skips the poster catalog. Online sources receive the displayed search title, type, language and applicable episode fields. The year helps rank results and name folders locally. The original path is never a search parameter.
4. Look for **Video release** in the results. **Save 2 and review** downloads the pair. **Save 1 and review** reuses a saved track. **Review pair** uses two existing files. You can always check individual rows yourself.

An automatic suggestion requires a single matching release for both languages, including the same cut, resolution, source and group. Movies require a year. Series require the same episode. Editing the detected identity or finding ambiguous releases leaves the choice to you. Filtering the results cannot turn an ambiguous pair into a recommendation.

**Timing review.** Each result must provide one distinct SRT. The app checks the saved filenames again and opens both files in **Editor**. For a recognized German and Arabic pair, German is editable and Arabic supplies the timing. When the evidence is strong and there are no manual matches, the editor can preview a shift or a gradual drift correction. Check the video separately for lip sync.

Automatic corrections require at least eight timing matches covering at least 60% of the longer cue list, at least a minute of dialogue span on both tracks, an offset within 30 seconds, and a timing tolerance of 200 ms or less. Corrected overlap must reach 90% and improve by at least ten percentage points. Choose **Apply Sync** or **Discard**. You can undo an applied change before exporting a new copy.

## Save and preview results

**Compare with** appears when a video, a matching title in the loaded Library, an editor track or a checked subtitle provides a reference. Hover over the estimate under a release for the reasons. **Best match first** sorts the current results without changing the files you checked. An exact release, edition, episode, source, frame rate or duration can provide stronger evidence than resolution or the audio codec. DDP 5.1 describes the audio mix. Confirm actual timing in Dual after download.

Use the square language badge beside **Save** to check the language. A successful download changes **Save** to **Preview**. Preview shows up to 400 lines, 512 characters per line, with a file picker for packs. A ZIP saved without extraction shows its path. Missing files bring back **Save**. **Retry** repeats a failed download.

Check rows to reveal actions at the bottom of the results. Choose **All** beside the language badges to remove the language filter. Selection survives filtering within one search. **Save** skips existing downloads and saves the rest in sequence. **Clear** deselects rows. Select one saved SRT in any supported language to send it to **Translate**. Translation still requires explicit approval.

Open **Downloads** with **Ctrl+8**. Pause after the current item, resume, cancel the current download or cancel the queue. Cancellation is checked between network reads and before archive processing. A blocked request may take time to stop. Once extraction begins it finishes. **Retry** starts a fresh transfer during the same session. **Search again** restores the title and language for a new search. Credentials and retry links stay out of history.

SubLoader remembers up to 500 downloads locally in `downloads.json` beside settings. **Settings → Downloads → Clear history** forgets paths without deleting files. Older files can still appear in Library through a folder scan.

## Reopen a saved episode

1. Open **Library** with Ctrl+2. It includes subtitle files in the download folder, individual files from download history and folders you add. Press F5 after moving files. Scans stay local and stop after five directory levels or 10,000 entries.
2. Search by title, filename, release or language. Open a movie or choose a series, season and episode. Use **Match title** to correct a name locally. **Find posters** explicitly looks up a [Cinemeta match](../POSTERS.md). Neither action renames the files.
3. Choose **Edit** beside an SRT, ASS, SSA or WebVTT file. When a release has a unique second-language match, the editor shows it as a locked reference. **Review pair** also opens both tracks in the editor. If several editions compete, drop the two files you want onto the grid.
4. In the [editor](editor-buttons.md), press Ctrl+S to open **Export**. Choose **SRT → Save a copy…** and a new filename. **Resume** remembers the file and cue on disk. Save before leaving to keep text or timing changes. Use **Locate file** if the last file moved.
5. The Library menu offers **Manage folders**. Removing a folder stops scanning it. **Forget Library activity** clears the metadata index, matches, up to 500 edited copy shortcuts and the last cue. Both actions leave files on disk. Download history is managed separately.

### Where Library details come from

Downloads keep their title and subtitle language through ZIP extraction. Each file has its own entry in the local `subtitle-index.json` beside settings. Open the file menu and choose **Technical details** for available provider information, original member name, matching NFO fields, accessibility clues and checksum. The index is separate from the download list. Scanning a folder rebuilds local clues, but cannot recover provider details that were never saved.

A matching season folder or consecutive sibling names can identify compact episode numbers like 101–110. For an unidentified group, **Match title** assigns one series while retaining episode numbers. Recently added uses the first recorded import time. Identical copies are flagged and left in place. A missing file with a unique matching checksum can recover its metadata after a move into a scanned folder.

## Combine two tracks

Open **Editor** (Ctrl+3) and drop two subtitle files onto the grid. If one file is already open, click **Dual** in the toolbar below the grid and choose the reference. Ctrl+7 opens Dual inside Editor. Ctrl+D hides or shows the second track and the matching controls.

From **Search**, choose **Save 2 and review** for a unique matching release or select two releases for the same movie or episode. Enable **Settings → Downloads → Extract archives** before downloading ZIPs. If one download fails, keep the successful file and use **Save** for the missing language. For season packs use **Downloads → Episode pairs**.

```mermaid
flowchart TD
    Local["Drop two files"] --> Dual["Editor in Dual mode"]
    Search["Review a pair from Search or Library"] --> Dual
    Dual --> Check{"Correct timing on the right?"}
    Check -->|No| Swap["Swap tracks"]
    Swap --> Check
    Check -->|Yes| Match["Link corresponding lines"]
    Match --> Preview["Preview Smart Sync"]
    Preview -->|Discard and adjust| Match
    Preview -->|Apply Sync| Export["Export a new copy"]
```

1. Check both filenames and play a few lines. The left track is editable. The right track is locked. The outer columns show start and end times. **Swap tracks** exchanges the roles. Save any edits as an SRT copy before swapping.
2. Drag **Warte kurz.** from the German column onto **انتظر لحظة.** in the Arabic column, even if they are on different rows. Alternatively, turn on **Match** and click the two cues in turn. The editable cue immediately takes both timestamps from the reference.
3. For a split sentence, hold Ctrl and click consecutive cues on each side. Release Ctrl to link the group and split or merge the editable wording across the reference intervals. Keep groups in dialogue order. Use **Undo** to restore the original lines and times. Right-click and choose **Unlink match** to keep the edit and remove only the link.
4. Choose **Smart Sync**. Check [the proposed matches](smart-sync.md#review-offline-matches) and any suggested splits or merges. Uncertain changes need **Include group**. **Apply Sync** updates the editable track. **Discard** closes the preview and keeps earlier manual matches.
5. Press Ctrl+S, check **Include the reference as bilingual subtitles**, choose SRT, VTT, ASS or SSA and select **Save a copy…**. The editable dialogue appears above the reference. Unmatched lines are included. Leave the box clear to save just the editable track.

To test a timing method separately, open **Timing → Advanced timing and SRT export…**. Use automatic alignment with optional pins, manual speed and delay, line pairing or same-language comparison. **Generate preview** uses the current tracks. **Export SRT copy…** writes a separate file and leaves the grid unchanged.

### Timing and placement

For more layout options or to compare saved versions, choose **More → Advanced file comparison and export…**. This dialog reads SRT files from disk. Save an SRT copy first to include current edits. **Back to Editor** returns to the grid.

- **Compare** shows each track separately. **Playback** shows the reading order. Browse 32 intervals per page. **One track only** finds intervals with dialogue on just one track across the entire file. Select it again to clear the filter.
- **Timing reference** keeps one file’s times fixed. **Timing overlap** measures the share of subtitled time when both tracks are visible. A high overlap cannot verify the translation.
- **Options → Match recurring endings** removes short repeated differences in the end times of clearly paired lines. [See the timing rules](smart-sync.md#match-recurring-endings).
- **Options → Timing tolerance (ms)** adjusts nearby edges of overlapping cues against the selected reference. The default is 200 ms. After changing tolerance or encoding, choose **Return to preview**. For original timing, use zero tolerance and leave any shift off.
- **Preview shift** moves the non-reference track before applying tolerance. SubLoader looks locally for a consistent offset of 350 ms to 30 seconds across all thirds of both tracks. It requires at least eight matching cue times spanning a minute or more. The suggested change must bring overlap to at least 60% and improve it by at least 10 percentage points. Short samples, competing matches and changing delays may yield no suggestion.
- **Swap tracks** changes the reading order. The reference stays on the same file. **SRT**, **WebVTT** and **ASS · stacked** put the top text first. In compatible players, **ASS · separate** places the tracks on opposite screen edges. **ASS · reversed** places the bottom track above the top track while keeping the timing reference fixed.

**Undo shift** restores the previous timing. **Export…** includes every page and all unmatched dialogue, even with the filter on. Test the result in your intended player.

For a concrete example of short flashes and missing dialogue, [try the two sample tracks](acceptance-tests.md).

## Local models

1. Install and start [Ollama for Windows](https://ollama.com/download/windows). Use a trusted installation listening on `127.0.0.1:11434`. SubLoader disables HTTP proxies and redirects for these calls, uses fixed model names and rejects remote model metadata. The local service can read submitted dialogue.
2. Open **Editor → Translate** (Ctrl+4), then choose **Ollama → Check installed**. Choose **Download** only for the feature you need. [TranslateGemma 4B](https://ollama.com/library/translategemma:4b) is about 3.3 GB. [Qwen3 Embedding 0.6B](https://ollama.com/library/qwen3-embedding:0.6b) is about 639 MB. Review each model's terms. Ollama manages storage and integrity checks. Downloads require internet access and may leave partial data in Ollama's cache.
3. The dialog uses the current working copy. If the editor is empty, choose **Select SRT…**. Set **From** and **To**, authorize local processing and choose **Translate**. **Keep original dialogue** puts the translation below each original cue. Check the preview and choose **Save translated copy…**. Translation handles up to 5,000 cues, 4,096 bytes per cue and 4 MiB per SRT. Repeated identical cues reuse their translation within that job. Names, style and ambiguous dialogue need human review.
4. With one track open, **Open translation in Dual** puts the editable translation beside the locked original. With an existing reference, translate into its language and choose **Preview translation-based sync**. This aligns timing while keeping both original texts and your manual matches. Review the result before choosing **Apply Sync**.
5. To compare saved files, open **More → Advanced file comparison and export… → More tools → Local Qwen3 comparison**. Choose **Compare this pair locally** or **Rank local subtitles…** for up to eight alternative tracks. These actions submit the selected dialogue to local Ollama. **Review** reruns the chosen comparison before offering a correction. With the models installed, both features can run without internet access.

The matching model compares single lines and adjacent cue pairs in order. It excludes repeated passages and considers duration, nearby dialogue and time differences up to 60 seconds. Tracks must be sorted and contain 8–5,000 cues each. Sparse, ambiguous or inconsistent evidence can prevent a correction. Anchor counts describe timing evidence. Review translation quality separately and check **One track only** before exporting.

**Cancel** is cooperative. A pending local request may finish before the interface stops. If the service is unreachable, start Ollama and check the installed list. If the models exceed available memory, use the manual comparison below or choose a compatible extension worker.

## Compare bilingual candidates

- **Downloads → Episode pairs** groups extracted SRT files by saved title, year when known, season and episode. When several versions exist, choose both files. **Review pair** opens both files in the editor.
- In **More → Advanced file comparison and export…**, choose **More tools → Compare dialogue**. This accepts an SRT translation of the timing reference in the other language with identical timestamps. Compare the current pair or rank up to eight alternative files. Only the files you select are read. Unique normalized passages of one or two consecutive cues provide timing anchors. Paraphrases can go unmatched. The translation never replaces the original wording.
- Check the overlap, missing passages and drift. Preview a proposed correction before exporting. A sharp timing change can indicate an inserted scene. Keep the original timestamps if the comparison is uncertain.
- For recognized German or English over Arabic, **Translate gaps** saves a new SRT containing only top cues with no time overlap. Check the timeline first. The Translate dialog requires explicit approval before starting a worker. The result remains a separate file.
