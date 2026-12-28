# Browser subtitles for Edge and Chrome

Use this optional extension to play local subtitles on an HTML video. It runs independently of the desktop app. Only add captions on a page you trust. **The page can read the entire caption track**, even when hidden. The extension sends no network requests and passes no file paths to the page.

## Install from dev

1. Choose **Extensions → Save browser extension ZIP…** in SubLoader. Extract it to a permanent folder. With a source checkout, use the [browser folder](../browser) directly.
2. Open `edge://extensions` or `chrome://extensions`. Enable **Developer mode**, choose **Load unpacked** and select the folder containing manifest.json.
3. Open a video page and start playback. Open SubLoader from the browser toolbar. It requests access to the active tab when invoked. There is no permanent list of allowed websites.

Keep the folder in place. To update, replace the extracted files with the new version, reload the extension and refresh the video page. Remove the extension from the same browser settings page.

## Play subtitles

Choose the player, then select one bilingual export or two separate files in reading order. Click **Add subtitles**. For files with different cuts or drift, first review timing in **Dual subtitles** on desktop and load the corrected export. Separate tracks use exact cue boundaries, including short unmatched intervals.

- Use UTF-8 SRT or WebVTT with up to 4 MiB and 12,000 cues per file. Styling and positioning are discarded. The player displays plain text.
- Reopen the popup to swap two tracks, hide or show captions, or move both tracks in 250 ms steps up to 60 seconds. Click the offset to reset it.
- **Remove** clears and disables the SubLoader track. An empty label may remain until page reload. Replacement starts at zero offset. Refreshing the page ends the session. No source file is modified.
- If captions overlap with the site's own captions, switch those off in the player. Custom players may suppress native text tracks. If the video is embedded from another origin, open the player in its own tab where available. Browser settings pages are unsupported.

## Acceptance checks

Run `node --test tests/browser.test.mjs` from the repository root. Rust tests verify the desktop ZIP contents and refusal to overwrite files.

On Windows, load the extracted ZIP in both browsers. Use a trusted video longer than six seconds with [German](samples/morning.de.srt) above [Arabic](samples/morning.ar.srt). At two seconds check line order and punctuation in normal and fullscreen playback. Seek to 5.5 seconds and confirm Arabic alone. Close and reopen the popup, swap, change timing, reset and remove. Confirm the original player tracks remain available. Try a second player and an unsupported page.
