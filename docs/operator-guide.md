# Everyday tasks

## Download a subtitle

For offline use select subtitles.db and the matching opensubs.db under Library. The first provides search metadata and the second supplies files. Return to Search. For online use enable online search under Settings → Providers, enter your own key and save credentials.

Enter a title, language and optional season and episode. Press Enter. Filter results locally to find the matching release. Select Download and choose a destination if prompted. Check the title or episode subfolder. If you find a ZIP, check Settings → Downloads → Extract archives.

## Diagnose Arabic text

1. Open a copy in a Unicode-aware editor. Compare a short line such as “مرحبًا، كيف حالك؟” with Tools → Encoding.
2. Start with Auto for Unicode. For known legacy Arabic input select Windows-1256. Save a new UTF-8 copy only after verifying the text.
3. If the file reads correctly elsewhere but shows squares in SubLoader, record the app version and Windows build. Repeated conversion risks changing good text.
4. For bilingual output inspect the raw cue. If two lines become one in playback, try the same file in another player. Record player names, versions and line counts.

See [known issues](../BUG_HUNT.md) and [editing workflows](user-flows.md).
