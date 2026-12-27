# Search and Tools redesign proposal

Scope is [v0.9 candidate d751033](https://github.com/hocineND/SubLoader/tree/d751033e80469ea3700157244823f1545891ae88), specifically the multiple-language Search page. This is a proposed change. The handbook's baseline is main.

## Search for a title first

Place **All · Movies · TV series** beside the title field. Default to All. Keep selected languages visible as removable chips and make Search the primary action. Enter submits. Keep provider choice in Search options. Retain the query and languages when switching type.

| Mode | Visible filters | Results |
| --- | --- | --- |
| All | Languages, optional year | Separate Movies, TV series and Unclassified sections. Show a count for each. Never bury films in a season tree |
| Movies | Languages, optional year | Group by resolved film title and year. Show release variants underneath. Omit season and episode from requests |
| TV series | Languages, season, episode | Group by show, season and episode. Give specials and season packs clear labels |

Switching away from TV clears active episode constraints. Apply the mode to provider requests where supported. When an untyped response is capped, explain that coverage is incomplete. Filtering one page of TV matches cannot recover missing films. In All, seek candidates of both types from sources that support typed searches. Deduplicate by provider file ID where available. Keep title IDs and years when supplied. Never infer a film from missing episode fields alone.

## Resolve identity once

Use the same resolved title, type and episode information in the result row, preview and download destination. Show the proposed folder before saving.

| Input | Expected destination or action |
| --- | --- |
| Dune, film, 2021, provider season 0 | Dune (2021) |
| A Street Cat Named Bob, film, no year available | A Street Cat Named Bob |
| Show.S00E02, confirmed TV special | Show S00E02 |
| No type, season zero alone | Unclassified, title-only folder |
| Provider says episode 1, release says S01E02 | Flag conflict, show both values, let the user resolve it before filing under an episode |
| Same title and different years | Separate film entries and folders |

Preserve filename safety and existing files. Leave old directories in place.

## Reduce visual clutter

- Replace the repeated query summary, completed search line and result tally with one toolbar showing visible/total, language and text filters. Keep a single temporary download confirmation with Open folder. Never carry it into Tools as a permanent heading.
- Show a readable title and year or episode first. Give language, release, provider and action predictable columns. Expose the full release name on focus or hover. Use drawn disclosure chevrons with accessible names because the screenshot shows squares at the group controls.
- In Tools, show the selected filename with full path on demand. Keep source encoding in secondary options. Use one prominent action per step. On wide windows place controls beside a preview or findings list. Stack on narrow windows.
- Validation starts with a file picker and a short explanation. Move thresholds into details. After validation, show error and warning counts with navigable findings.
- Bilingual merge shows two compact track rows, Swap, a readable two-line sample and a single export action after preview. Keep Arabic direction independent of the surrounding interface.

## Evidence and checks

[Provider requests](https://github.com/hocineND/SubLoader/blob/d751033e80469ea3700157244823f1545891ae88/src/providers.rs) explicitly select TV for SubDL when season is supplied. No movie selector exists. The reported search showed 16 TV results from one source. The raw provider response was unavailable, so the exact reason for missing film matches remains open.

[Classification](https://github.com/hocineND/SubLoader/blob/d751033e80469ea3700157244823f1545891ae88/src/result_tree.rs) accepts season zero and prefers provider episode metadata. [Search](https://github.com/hocineND/SubLoader/blob/d751033e80469ea3700157244823f1545891ae88/src/search_ui.rs) passes this classification to [folder naming](https://github.com/hocineND/SubLoader/blob/d751033e80469ea3700157244823f1545891ae88/src/storage.rs). This reproduces the naming logic by inspection. Exact metadata for the pictured files is unknown.

Test the table above with synthetic provider responses. Search the same title with German and Arabic selected across all modes, including TV → Movies after selecting S01E01. Inspect outgoing filters and final paths. Repeat with one unavailable source, a capped TV page, offline-only results, narrow windows, keyboard navigation and both themes.
