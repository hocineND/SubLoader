# Baseline review

Revision [65f5dcb](https://github.com/hocineND/SubLoader/tree/65f5dcb5a58947b70a51a46c2d1b2bf16a308e3d). Static source and screenshot review.

| Evidence | Finding | Remaining check |
| --- | --- | --- |
| [Shell](../../src/app.rs) and [settings](../../src/settings_ui.rs) | Separate settings categories and shared library configuration | Narrow layouts and touch |
| [Search](../../src/search_ui.rs) | Source availability and result controls | Live credentials and offline archive pairing |
| [Tools](../../src/tools_ui.rs) and [editor](../../src/editor_ui.rs) | Eight operations, preview and unsaved state guards | File picker cancellation and exit on Windows |
| [Merge](../../src/subtitle_ops.rs) and reported timing | Exact boundaries explain short intervals | Repeat with the candidate tolerance |
| Reported preview and playback | Squares in preview and one mixed line in player | Inspect raw export, font shaping and player rendering |

No runtime, performance or release certification follows from this review. Keep later observations tied to their own build.
