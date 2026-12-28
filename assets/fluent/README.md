# Fluent System Icons

SubLoader bundles 46 icons from [Microsoft Fluent System Icons](https://github.com/microsoft/fluentui-system-icons/tree/acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331) under the [MIT license](LICENSE.txt). The license is also available under Settings → About.

The source is pinned to commit `acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331`. The table lists files relative to the upstream `assets/` directory. Indices correspond to the declaration order of `Icon` in [icons.rs](../../src/icons.rs).

## Layout

Use the 20-unit SVG for each entry. Replace the path fill `#212121` with white, retain transparency and rasterize to 60 × 60 pixels. Center each result in a transparent 64 × 64 cell. Lay out eight cells per row from the upper left in a 512 × 384 RGBA PNG. Leave the last two cells empty. Use the same order if updating artwork. The renderer tints the sheet for the current theme and samples inside the padding. Icons require no installed icon font or online access.

| Index | Rust variant | Upstream SVG |
| ---: | --- | --- |
| 0 | `Search` | `Search/SVG/ic_fluent_search_20_regular.svg` |
| 1 | `Library` | `Library/SVG/ic_fluent_library_20_regular.svg` |
| 2 | `Toolbox` | `Toolbox/SVG/ic_fluent_toolbox_20_regular.svg` |
| 3 | `Translate` | `Translate/SVG/ic_fluent_translate_20_regular.svg` |
| 4 | `PuzzlePiece` | `Puzzle Piece/SVG/ic_fluent_puzzle_piece_20_regular.svg` |
| 5 | `Settings` | `Settings/SVG/ic_fluent_settings_20_regular.svg` |
| 6 | `Navigation` | `Navigation/SVG/ic_fluent_navigation_20_regular.svg` |
| 7 | `ArrowDownload` | `Arrow Download/SVG/ic_fluent_arrow_download_20_regular.svg` |
| 8 | `Clock` | `Clock/SVG/ic_fluent_clock_20_regular.svg` |
| 9 | `Merge` | `Merge/SVG/ic_fluent_merge_20_regular.svg` |
| 10 | `TextFont` | `Text Font/SVG/ic_fluent_text_font_20_regular.svg` |
| 11 | `Edit` | `Edit/SVG/ic_fluent_edit_20_regular.svg` |
| 12 | `DocumentText` | `Document Text/SVG/ic_fluent_document_text_20_regular.svg` |
| 13 | `Broom` | `Broom/SVG/ic_fluent_broom_20_regular.svg` |
| 14 | `ShieldCheckmark` | `Shield Checkmark/SVG/ic_fluent_shield_checkmark_20_regular.svg` |
| 15 | `ArrowSync` | `Arrow Sync/SVG/ic_fluent_arrow_sync_20_regular.svg` |
| 16 | `Options` | `Options/SVG/ic_fluent_options_20_regular.svg` |
| 17 | `Color` | `Color/SVG/ic_fluent_color_20_regular.svg` |
| 18 | `Globe` | `Globe/SVG/ic_fluent_globe_20_regular.svg` |
| 19 | `Database` | `Database/SVG/ic_fluent_database_20_regular.svg` |
| 20 | `DeveloperBoard` | `Developer Board/SVG/ic_fluent_developer_board_20_regular.svg` |
| 21 | `Info` | `Info/SVG/ic_fluent_info_20_regular.svg` |
| 22 | `ChevronLeft` | `Chevron Left/SVG/ic_fluent_chevron_left_20_regular.svg` |
| 23 | `ChevronRight` | `Chevron Right/SVG/ic_fluent_chevron_right_20_regular.svg` |
| 24 | `ChevronDown` | `Chevron Down/SVG/ic_fluent_chevron_down_20_regular.svg` |
| 25 | `ChevronUp` | `Chevron Up/SVG/ic_fluent_chevron_up_20_regular.svg` |
| 26 | `ArrowSwap` | `Arrow Swap/SVG/ic_fluent_arrow_swap_20_regular.svg` |
| 27 | `List` | `List/SVG/ic_fluent_list_20_regular.svg` |
| 28 | `Grid` | `Grid/SVG/ic_fluent_grid_20_regular.svg` |
| 29 | `Warning` | `Warning/SVG/ic_fluent_warning_20_regular.svg` |
| 30 | `DismissCircle` | `Dismiss Circle/SVG/ic_fluent_dismiss_circle_20_regular.svg` |
| 31 | `CheckmarkCircle` | `Checkmark Circle/SVG/ic_fluent_checkmark_circle_20_regular.svg` |
| 32 | `MoviesAndTv` | `Movies and TV/SVG/ic_fluent_movies_and_tv_20_regular.svg` |
| 33 | `Tv` | `TV/SVG/ic_fluent_tv_20_regular.svg` |
| 34 | `FolderOpen` | `Folder Open/SVG/ic_fluent_folder_open_20_regular.svg` |
| 35 | `Dismiss` | `Dismiss/SVG/ic_fluent_dismiss_20_regular.svg` |
| 36 | `Save` | `Save/SVG/ic_fluent_save_20_regular.svg` |
| 37 | `DocumentSearch` | `Document Search/SVG/ic_fluent_document_search_20_regular.svg` |
| 38 | `Filter` | `Filter/SVG/ic_fluent_filter_20_regular.svg` |
| 39 | `Image` | `Image/SVG/ic_fluent_image_20_regular.svg` |
| 40 | `SearchFilled` | `Search/SVG/ic_fluent_search_20_filled.svg` |
| 41 | `LibraryFilled` | `Library/SVG/ic_fluent_library_20_filled.svg` |
| 42 | `ToolboxFilled` | `Toolbox/SVG/ic_fluent_toolbox_20_filled.svg` |
| 43 | `TranslateFilled` | `Translate/SVG/ic_fluent_translate_20_filled.svg` |
| 44 | `PuzzlePieceFilled` | `Puzzle Piece/SVG/ic_fluent_puzzle_piece_20_filled.svg` |
| 45 | `SettingsFilled` | `Settings/SVG/ic_fluent_settings_20_filled.svg` |
