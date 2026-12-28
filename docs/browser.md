# Browser subtitles for Edge and Chrome

Use this optional extension to play local subtitles on an HTML video. It runs independently of the desktop app. Only add captions on a page you trust. **The page can read the entire caption track**, even when hidden. The extension sends no network requests and passes no file paths to the page.

## Install from dev

1. Choose **Extensions → Save browser extension ZIP…** in SubLoader. Extract it to a permanent folder. With a source checkout, use the [browser folder](../browser) directly.
2. Open `edge://extensions` or `chrome://extensions`. Enable **Developer mode**, choose **Load unpacked** and select the folder containing manifest.json.
3. Open a video page, start playback and click SubLoader in the browser toolbar. Choose **Allow all sites** for automatic detection or **Use per-site access** to approve individual players.

Keep the folder in place. To update, replace the extracted files with the new version, reload the extension and refresh the video page. Remove the extension from the same browser settings page.

## Automatic detection

In version 1.3.0, choose **Allow all sites** and confirm once in Edge or Chrome. This gives SubLoader permission to read and change data on all HTTP and HTTPS sites until revoked. If the browser closes the popup during confirmation, reopen it. The browser remembers the grant.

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

## Play subtitles

Choose the player, then select one bilingual export or two separate files in reading order. Click **Add subtitles**. For files with different cuts or drift, first review timing in **Dual subtitles** on desktop and load the corrected export. Separate tracks use exact cue boundaries, including short unmatched intervals.

- Use UTF-8 SRT or WebVTT with up to 4 MiB and 12,000 cues per file. Styling and positioning are discarded. The player displays plain text.
- Reopen the popup to swap two tracks, hide or show captions, or move both tracks in 250 ms steps up to 60 seconds. Click the offset to reset it.
- **Remove** clears and disables the SubLoader track. An empty label may remain until page reload. Replacement starts at zero offset. Refreshing the page ends the session. No source file is modified.
- If captions overlap with the site's own captions, switch those off in the player. Custom players may suppress native text tracks. Browser settings pages are unsupported.

## Acceptance checks

Run `node --test tests/browser.test.mjs` from the repository root. Rust tests verify the desktop ZIP contents and refusal to overwrite files.

On Windows, load the extracted ZIP in both browsers. Use a trusted video longer than six seconds with [German](samples/morning.de.srt) above [Arabic](samples/morning.ar.srt). At two seconds check line order and punctuation in normal and fullscreen playback. Seek to 5.5 seconds and confirm Arabic alone. Close and reopen the popup, swap, change timing, reset and remove. Confirm the original player tracks remain available. Try a second player and an unsupported page.

For automatic detection, approve **Allow all sites** once. Try a page with a paused preview and a video that starts late inside a redirected frame. Check that the popup selects the playing video and knows its final host. Choose a file, replace the video element and confirm the replacement receives no captions. Open another site and restart the browser to verify that no further prompt appears. Turn off automatic access and check that per-site controls return.

In per-site mode, try a page with two HTTPS players and an unrelated frame. Have one player redirect to another host. Right-click that player and check that the popup identifies its final host. Verify **Scan page** returns to the general player list. Deny the prompt first. Then approve only the selected host, add a track to the second video and confirm that the first stays unchanged. Navigate the chosen frame before adding a replacement. Confirm that a refresh is needed. Remove captions, revoke access and reopen the popup to verify that the host requires approval again.
