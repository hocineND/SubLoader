# Poster-first search

Type a title and press Enter or select the magnifying glass. **All** alternates between movie and series matches in catalog order. Use the type filters below the title to narrow the gallery. Select a year or switch to list view if needed. The entire poster and its caption select the title and load subtitles. **Back to titles** restores the query, type, view and year filter. **Ctrl+F** returns focus to the title.

## Browse without a title

Leave the search field empty and choose **Browse popular on Cinemeta**. This option requires Show posters and an enabled online subtitle source. **All** mixes up to 12 movies and 12 TV series. Change type to load a different collection. Genre and year narrow the loaded cards locally. **Close** returns to the empty field. If browsing fails, retry or type a title.

Select a card to start subtitle search immediately. **Title details** expands the available genres, runtime, IMDb rating, synopsis, director and cast. **Back to titles** restores the gallery, including the genre and year filters. A missing synopsis or failed details request does not interrupt subtitle search.

## Direct search and privacy

Choose **Search by text** to skip the catalog, or turn off **Settings → Providers → Show posters** for direct searches. An unavailable or empty catalog, queries outside 2–160 characters and offline searches fall back to direct search.

The picker uses the [Cinemeta catalog manifest](https://v3-cinemeta.strem.io/manifest.json) and movie/series search catalogs. No personal poster key, shared token, streaming endpoint or background service is used. Catalog availability and third-party rights may change. Confirm the intended distribution and artwork permissions before shipping. This prototype does not redistribute a poster collection.

- Submitting an online poster search sends the title and media type to Cinemeta. Its image hosts receive requests for visible artwork, with up to three thumbnail requests at a time in the active gallery. In-flight requests can finish after the panel closes.
- Browsing popular titles requests the selected catalog types without a search term. Expanding **Title details** sends the selected IMDb ID and type to Cinemeta only when no details were supplied and online poster access is enabled. Information is held in memory with the gallery.
- Library keeps the selected title, type, year, IMDb ID and artwork links for catalog matches in local settings. Folder scans never submit filenames. **Match title → Find posters** sends the title and type. Visible matches may fetch artwork when an online source is enabled and **Show posters** is on. Offline and Local folder selections disable this. Decoded Library artwork stays in memory.
- Catalog requests use an isolated client. They receive no subtitle credentials. Local-only mode and the Offline provider disable lookup.
- Cards retain decoded thumbnails only in memory for the active results. Missing or unsupported artwork falls back to the title, year when supplied and type.
- The selected ID goes to enabled online subtitle providers. Their own credential requirements still apply. The local database searches by title. Selecting a movie or series adds the supplied year to the output folder.

## Manual verification before release

1. Search a title shared by a film and series. Check the two categories, artwork hosts and year against the live response.
2. Select each type. Verify that online subtitle requests use the correct IMDb identifier and type. Change the title and check that the old identifier disappears.
3. Disable online mode, or choose Offline. Confirm no new catalog requests. Test direct search during a catalog outage.
4. Browse popular titles, combine genre and year filters, choose a card and return. Confirm filters survive. Close the gallery and check that no blank subtitle search runs.
5. Expand details on a title from text search. Simulate an unavailable metadata service and verify subtitle downloads still work.
6. Check a narrow window, keyboard focus, poster grid wrapping and a missing image. Reopen after closing and verify old results do not replace the new query.
