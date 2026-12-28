# Optional poster lookup

Enable online mode in Settings. On Search choose All, Movies or TV series, enter a title, then choose **Find posters**. Switch between Posters and List, or filter the returned matches by release year. Select a card or list row, set season and episode if appropriate and press **Search**. Back to titles restores the local results and year filter without repeating the catalog request. Clear selection to return to plain text matching. Direct Search skips Cinemeta.

The picker uses the [Cinemeta catalog manifest](https://v3-cinemeta.strem.io/manifest.json) and movie/series search catalogs. No personal poster key, shared token, streaming endpoint or background service is used. Catalog availability and third-party rights may change. Confirm the intended distribution and artwork permissions before shipping. This prototype does not redistribute a poster collection.

- Explicit lookup sends the title and media type to Cinemeta. Its image hosts receive requests for visible artwork. In-flight requests can finish after the panel closes.
- Catalog requests use an isolated client. They receive no subtitle credentials. Local-only mode and the Offline provider disable lookup.
- Cards retain decoded thumbnails only in memory for the active results. Missing or unsupported artwork falls back to the title, year when supplied, type and IMDb identifier.
- The selected ID goes to enabled online subtitle providers. Their own credential requirements still apply. The local database searches by title. An exact movie selection adds the supplied year to the output folder.

## Manual verification before release

1. Search a title shared by a film and series. Check the two categories, artwork hosts and year against the live response.
2. Select each type. Verify that online subtitle requests use the correct IMDb identifier and type. Change the title and check that the old identifier disappears.
3. Disable online mode, or choose Offline. Confirm no new catalog requests. Test direct search during a catalog outage.
4. Check a narrow window, keyboard focus, horizontal scrolling and a missing image. Reopen after closing and verify old results do not replace the new query.
