# Browser subtitles for Edge and Chrome

Use this optional extension to play local subtitles on an HTML video. It runs independently of the desktop app. Only add captions on a page you trust. **The page can read the entire caption track**, even when hidden. The extension sends no network requests and passes no file paths to the page.

## Install from dev

1. Choose **Extensions → Save browser extension ZIP…** in SubLoader. Extract it to a permanent folder. With a source checkout, use the [browser folder](../browser) directly.
2. Open `edge://extensions` or `chrome://extensions`. Enable **Developer mode**, choose **Load unpacked** and select the folder containing manifest.json.
3. Open a video page and start playback. Open SubLoader from the browser toolbar. It requests access to the active tab when invoked. You can use videos on the page itself without granting any additional site access.

Keep the folder in place. To update, replace the extracted files with the new version, reload the extension and refresh the video page. Remove the extension from the same browser settings page.

## Embedded players

If a site loads its player from another domain, SubLoader 1.2.1 or later can request access to that player.

1. Start playback and open SubLoader. Select the expected hostname under **Player site**. **This page** switches back to videos on the main page. The list comes from visible HTTPS frames and can include unrelated embeds.
2. Check the hostname, then click **Allow player** and confirm the browser prompt only if you trust that site. If the popup closes, reopen it. The browser remembers the grant for that HTTPS host across tabs. Declining keeps access off.
3. Choose the video under **Player**, then select the subtitle files. If a player loads late, click **Refresh**. Refreshing or switching sites clears the file pickers.
4. To stop sharing, choose **Remove** to clear the captions, then **Revoke access** for that site. Revoking permission alone cannot recall text already shared. Reload any other tabs where captions were added. Browser extension settings also allow site access changes.

Only the selected document receives caption data. Discovery checks the frame's actual origin. A redirect to a different host, a nested third-party player or a nonstandard port can prevent a match. Try opening the player in a separate tab if the site allows it.

## Play subtitles

Choose the player, then select one bilingual export or two separate files in reading order. Click **Add subtitles**. For files with different cuts or drift, first review timing in **Dual subtitles** on desktop and load the corrected export. Separate tracks use exact cue boundaries, including short unmatched intervals.

- Use UTF-8 SRT or WebVTT with up to 4 MiB and 12,000 cues per file. Styling and positioning are discarded. The player displays plain text.
- Reopen the popup to swap two tracks, hide or show captions, or move both tracks in 250 ms steps up to 60 seconds. Click the offset to reset it.
- **Remove** clears and disables the SubLoader track. An empty label may remain until page reload. Replacement starts at zero offset. Refreshing the page ends the session. No source file is modified.
- If captions overlap with the site's own captions, switch those off in the player. Custom players may suppress native text tracks. Browser settings pages are unsupported.

## Acceptance checks

Run `node --test tests/browser.test.mjs` from the repository root. Rust tests verify the desktop ZIP contents and refusal to overwrite files.

On Windows, load the extracted ZIP in both browsers. Use a trusted video longer than six seconds with [German](samples/morning.de.srt) above [Arabic](samples/morning.ar.srt). At two seconds check line order and punctuation in normal and fullscreen playback. Seek to 5.5 seconds and confirm Arabic alone. Close and reopen the popup, swap, change timing, reset and remove. Confirm the original player tracks remain available. Try a second player and an unsupported page.

For embedded playback, try a page with two HTTPS players and an unrelated frame. Deny the prompt first. Then approve only the selected host, add a track to the second video and confirm that the first stays unchanged. Navigate the chosen frame before adding a replacement. Confirm that a refresh is needed. Remove captions, revoke access and reopen the popup to verify that the host requires approval again.
