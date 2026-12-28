# Browser subtitles for Edge and Chrome

Use this optional extension to play local subtitles on an HTML video. It runs independently of the desktop app. Only add captions on a page you trust. **The page can read the entire caption track**, even when hidden. The extension passes no file paths to the page. Timing and dictionary matching work offline. If you explicitly enable the Qwen3 fallback, Smart Sync can send selected lines to Ollama on this computer.

## Install SubLoader Browser 2.3.1 from dev

1. Choose **Extensions → Save browser extension ZIP…** in SubLoader. Extract it to a permanent folder. With a source checkout, use the [browser folder](../browser) directly.
2. Open `edge://extensions` or `chrome://extensions`. Enable **Developer mode**, choose **Load unpacked** and select the folder containing manifest.json.
3. Open a video page, start playback and click SubLoader in the browser toolbar. Choose **Allow all sites** for automatic detection or **Use per-site access** to approve individual players.

Keep the folder in place. To update, replace the extracted files with the new version, reload the extension and refresh the video page. Remove the extension from the same browser settings page.

## Automatic detection

Choose **Allow all sites** and confirm once in Edge or Chrome. This gives SubLoader permission to read and change data on all HTTP and HTTPS sites until revoked. If the browser closes the popup during confirmation, reopen it. The browser remembers the grant.

Open SubLoader on a video page. The popup looks for videos in the active tab, including nested players and players that redirect to another site. It keeps looking while you wait for playback. It prefers an existing subtitle session, then fullscreen and playing videos. If several players appear, check the selected site before you choose a file.

Selecting a player or file stops automatic switching. **Add subtitles** sends the text to that player only. If the document or video element changes, choose **Refresh** and select the file again. Automatic detection registers an isolated listener in eligible frames. It does not collect browsing history, request media URLs or load subtitles by itself.

Choose **Remove** to clear any captions you added, then **Turn off** to return to per-site access. Reload open pages to clear existing listeners. You can also change permissions in the browser’s extension settings. Some sandboxed frames, protected browser pages and players without a visible HTML video are unavailable.

## Per-site access and manual selection

Choose **Use per-site access** to work on the page itself without granting additional access. You can switch to automatic detection later with **Allow all sites**.

If the video is playing but the toolbar cannot find it, right-click inside the video and choose **Use this player** in Edge or Chrome. This is available from version 1.2.2. If the popup stays closed, click the SubLoader toolbar icon in the same tab.

1. Check the hostname shown under **Player site**. Redirected and nested players may have a different host from the page. A site may replace the browser’s right-click menu. If that happens, try the toolbar or open the player in its own tab where available.
2. Choose **Allow player** only if you trust that host. Edge or Chrome remembers access for that HTTPS host across tabs. If the popup closes, reopen it. Declining keeps access off.
3. Choose the video under **Player**, then select your subtitle files. If loading takes a moment, use **Refresh**. If the frame changes, right-click it again. **Scan page** clears the right-click selection and returns to your usual detection mode. Changing the selection clears the file pickers.
4. Choose **Remove** to clear captions, then **Revoke access** for that site. Revoking permission cannot recall text already shared. Reload other tabs where captions were added. Browser extension settings also allow site access changes.

In per-site mode the toolbar checks the page, its readable frames and the actual documents on approved player hosts. It lists visible HTTPS embeds, including frames inside approved players. A listed host can be unrelated to the video. A right-click targets the browser’s frame ID directly. Only the inspected document receives captions. If navigation replaces it, the operation stops.

The shortcut keeps a tab-specific selection containing the top document ID, frame ID and player origin. It stores no media URL or file path and requires no browsing-history permission. Opaque sandboxed frames and third-party players without a standard HTTPS origin may be unavailable.

## Use your desktop library

1. Open **Library → Add folder** in the extension and choose the folder where SubLoader saves subtitles. Approve read access in the folder picker. You can link several folders. The desktop app can stay closed.
2. Return to the player and reopen the extension. The **Subtitles** panel suggests local files using the page title, year and episode indicators such as `S01E02` or `/watch/tv/224377/1/2`. Review the episode and language. For vague or localized titles, enter part of the filename or title and choose **Find**.
3. Choose a top track and optionally a bottom track. **Browse** lets you mix files from elsewhere with library tracks. Use **Add subtitles** or **Apply synced tracks** to send the selected dialogue to the player. **Match timing** opens the selected pair for local review.

The extension reads names from linked folders, including new downloads, each time you open it on a player or refresh. It scans up to 10,000 entries and five subfolder levels, showing up to 30 matches. It does not read the desktop app’s private database, poster matches or saved edits outside linked folders. Folder handles stay in this browser profile. If access expires, choose **Library → Reconnect**. **Forget** removes the link without changing files. On browsers without folder access, use **Choose file**.

## Sync two tracks

With two files selected, choose **Top** or **Bottom** as the timing reference. When only the second filename is recognized as Arabic, SubLoader initially selects the second track. Check the choice before playing. **Add subtitles** automatically fixes [recurring end differences](smart-sync.md#match-recurring-endings) on clear pairs. Uncheck **Match recurring endings** to leave them alone. This playback step runs locally without a model.

Use **Sync before playback** to preview a correction for two selected files and **Apply synced tracks** to play it. To adjust the timing by hand, pin matching lines, or save an SRT, open **Sync two tracks**. For the desktop workflow, a two-second example and optional local model setup, see [Smart Sync](smart-sync.md).

Keep using **Match timing** when you want to move words between individual lines and edit groups.

## Match subtitle timing

Use this when the Arabic file fits the film and you want to keep an existing German translation. Click **Match timing** in the toolbar popup. If you have already selected both tracks, the popup reads them and passes their dialogue and timings directly to the new extension tab. The selected timing reference is shown first. Otherwise choose the two files in the new tab.

1. Put the correctly timed file under **Timing reference** and the existing translation under **Original wording**. Use **⇄** to reverse the roles. The matcher compares the pattern of pauses and durations, allowing for offsets, drift, extra dialogue, split lines and cuts. It does not translate or verify meaning.
2. Check the opening, middle and ending. **Review** highlights uncertain matches. Select a row to move wording between neighboring rows, join or separate groups, or accept a match. When a whole section is off, use **Match two lines** to link the same sentence in both languages and recalculate. Recalculation replaces manual group edits. **Undo** restores the last review.
3. **Download matched SRT** writes only the wording track, with the timing taken from the reference. A German sentence spanning two Arabic cues uses the entire interval. Two German cues for one Arabic cue are joined with a line break. Unmatched reference cues stay empty. **Unplaced** lists German lines without reference timestamps. Attach them to a nearby match or save them separately with their original times before exporting. Changes are held only in this tab.
4. Use the resulting SRT in the player with your unchanged Arabic file. For two independently styled languages, select the German result as the top track and the original Arabic file as the bottom track.

In the desktop app, **Dual subtitles → More tools → Save review…** creates a self-contained HTML file containing both original SRT tracks. Keep the file private. The optional **Save with Qwen3…** action uses an installed local Ollama model to suggest removable sentence links. The normal workflow runs without a model. Review files support up to 12,000 sorted cues per track. Local model matching requires 8–5,000 cues and at least eight usable unique passages on each side.

## Play subtitles

Choose one file or two separate files in reading order. An already combined bilingual export counts as one track. Use separate files for independent styling, timing and learning mode. For different cuts or drift, try **Sync before playback** or use **Tools → Sync** on desktop.

- Read SRT, WebVTT, ASS, SSA, MicroDVD and SubViewer text with up to 4 MiB and 12,000 cues per file. Imported styling, fonts and effects are discarded. Bitmap SUB/VobSub and ASS vector drawings are unsupported.
- **Encoding & frame rate** lets you override automatic detection for each file. Automatic mode reads UTF-8 and Unicode byte order marks, then estimates Arabic Windows-1256 or Western Windows-1252 for legacy files. MicroDVD files without a frame-rate header use 25 fps unless changed.
- **Style** previews independent fonts, sizes, colors and background opacity. Choose **Save style**. Move the pointer over the video to show the SubLoader menu, or drag the grip above the captions to reposition them. Text can be selected. **Copy** copies the visible lines when the browser permits clipboard writes.
- **Playback** lets you change either track or both together in 250 ms steps up to 60 seconds. Click the delay to reset the selected tracks. **Swap** exchanges the tracks and their individual offsets. Previous, replay, next and loop follow the top subtitle’s timing on seekable video.
- Turn on **Reveal bottom line on hover or tap** to practice with a translation. **Pause while reading on hover** resumes only if SubLoader paused the video. Optional gap skipping uses gaps of at least three seconds across both tracks, which can include dialogue missing from the files. Music skipping uses markers such as `[Music]` or musical notes. Neither feature analyzes audio.
- If the overlay cannot be displayed, for example in a video-only fullscreen player, SubLoader can use native captions. You can also select them in **Playback**. Native captions use the player’s styling and lack hover controls. In native learning mode the bottom track stays hidden until you disable learning mode. Some players suppress native captions.
- The extension’s storage permission remembers display and playback preferences locally. File contents, offsets and loops stay with the current session. **Remove** clears the captions and overlay. The browser may show an empty track entry until reload. Replacing the files resets timing. Refreshing the page ends the session.

### Shortcuts

Focus the video and hold **Alt**. The shortcuts ignore typing fields. Browser or site shortcuts may take priority.

| Key | Action |
| --- | --- |
| J / K / L | Previous, replay, next |
| U | Toggle looping the current top line |
| G / H | Shift both tracks earlier or later |
| S | Show or hide captions |
| Y | Toggle learning mode |

## Acceptance checks

Run `node --test tests/browser.test.mjs` from the repository root. Rust tests verify the desktop ZIP contents and refusal to overwrite files. The local DOM test uses Edge when available on Windows Actions. Set `SUBLOADER_BROWSER_BIN` to an absolute Chromium browser executable to run it elsewhere. It exercises a local video element without network or extension installation.

On Windows, load the extracted ZIP in both browsers. Use a trusted video longer than six seconds with [German](samples/morning.de.srt) above [Arabic](samples/morning.ar.srt). At two seconds check line order and punctuation in normal and fullscreen playback. Seek to 5.5 seconds and confirm Arabic alone. Close and reopen the popup, swap, change timing, reset and remove. Confirm the original player tracks remain available. Try a second player and an unsupported page.

Link a test folder with two episodes, choose the first episode and verify the suggestions. Check manual search, add a new file, refresh, then forget the folder and verify that the files remain. Test separate delays, a translated line on hover, drag, loop, saved styling and native fallback.

For automatic detection, approve **Allow all sites** once. Try a page with a paused preview and a video that starts late inside a redirected frame. Check that the popup selects the playing video and knows its final host. Choose a file, replace the video element and confirm the replacement receives no captions. Open another site and restart the browser to verify that no further prompt appears. Turn off automatic access and check that per-site controls return.

In per-site mode, try a page with two HTTPS players and an unrelated frame. Have one player redirect to another host. Right-click that player and check that the popup identifies its final host. Verify **Scan page** returns to the general player list. Deny the prompt first. Then approve only the selected host, add a track to the second video and confirm that the first stays unchanged. Navigate the chosen frame before adding a replacement. Confirm that a refresh is needed. Remove captions, revoke access and reopen the popup to verify that the host requires approval again.
