# From title to subtitles

[Handbook](README.md) · [Button reference](interactions.md)

## Find a movie or an episode

Type a title and press **Enter**. Leave **All** selected to see both movies and TV series. With several sources configured, **All sources** includes each available one. A single configured source needs no menu.

```mermaid
flowchart TD
    Start["Submit title"] --> Ready{"Source configured?"}
    Ready -->|No| Setup["Settings → Providers or Library"]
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
    Results -->|Unique matching pair| Both["Save both"]
```

- **Same title, different years** — filter the gallery by year and check the media type. Click the artwork or caption once to load subtitles. The back arrow restores the gallery, year and view. **Search by text** skips the gallery for this query.
- **Missing episode** — only seasons and episodes found in the returned rows appear. Providers may limit results. For a TV series, choose **Find another episode**, enter a season and optionally an episode, then choose **Find subtitles**. Clear the request with × to search the whole series again.
- **Offline search** — an index supplies matches. Saving one also requires its matching archive. For a direct search, choose **TV series** to get the episode controls.

With catalog metadata, a movie saves under `Title (Year)/`. Episode 3 of season 2 saves under `Title (Year)/Season 02/S02E03/`. Without a known year the year is omitted. When a listing conflicts with the filename, review the episode before accepting a destination.

## Combine two tracks

**Save both** looks for a single unambiguous release match in the filtered results. It checks filename details such as resolution, source and group. It cannot verify the translation or timing. If there are multiple possible pairs, choose the releases yourself.

```mermaid
flowchart TD
    Saved["Downloaded subtitles"] --> Pair{"Two suitable SRTs?"}
    Pair -->|Yes| Open["Open in Dual subtitles"]
    Pair -->|No| Manual["Choose files in Dual subtitles"]
    Local["Existing files"] --> Manual
    Open --> Check["Compare tracks"]
    Manual --> Check
    Check -->|Missing dialogue| Gaps["One track only"]
    Gaps --> Check
    Check -->|Timing or encoding issue| Adjust["Change settings and generate preview"]
    Adjust --> Check
    Check -->|Ready| Format{"Desired layout?"}
    Format -->|Stacked lines| Stacked["SRT or WebVTT"]
    Format -->|Separate edges| Positioned["ASS with separate positions"]
    Stacked --> Export["Export to a new file"]
    Positioned --> Export
```

1. For a downloaded pair, turn on **Settings → Downloads → Extract archives** before downloading ZIPs. If one download fails, keep the successful file and use **Save** for the missing language. For season packs, check that both files belong to the same episode.
2. Choose **Open in Dual subtitles** when offered. For local files use **Ctrl+7** and browse for two different SRTs. The top track sets the timing reference. A German and Arabic download pair normally opens with German on top.
3. Review **Compare** and **Playback preview**. **Swap tracks** changes the reference as well as line order. Under **Timing, encoding and downloads**, set tolerance to zero to keep both original timelines. After a manual timing or encoding change, choose **Generate preview**. The preview covers the first 200 merged intervals. **One track only** filters that preview and leaves the exported dialogue intact.
4. Choose SRT, WebVTT or ASS. For opposite screen edges, choose **ASS → Separate top and bottom positions**. Export to an unused filename and test in the intended player. The preview shows reading order. Actual placement depends on player support.

For a concrete example of short flashes and missing dialogue, [try the two sample tracks](acceptance-tests.md).
