# Interface and accessibility review

This draft uses the following ISO 9241 topics as design guidance. This is a review checklist. It does not assert conformance or certification.

| Reference | What changed in SubLoader | What to verify |
| --- | --- | --- |
| [9241-110:2020](https://www.iso.org/standard/75258.html) · Interaction principles | Media filters, explicit search feedback, disabled impossible actions and a safe return from the exit dialog | Find a movie without entering an episode. Recover from an empty search and an unsaved draft. |
| [9241-112:2025](https://www.iso.org/standard/87518.html) · Presentation of information | Consistent icon set, named statuses, selected markers, bilingual preview and light and dark palettes | Recognize the current page and errors without relying on color. Check German and Arabic together. |
| [9241-171:2025](https://www.iso.org/standard/86308.html) · Software accessibility | Keyboard shortcuts, larger controls, named actions and logical text for rendered subtitles through AccessKit | Check with Windows Narrator, keyboard only and touch. Record focus order and any missing names. |
| [9241-210:2019](https://www.iso.org/standard/77520.html) · Human-centred design | Tasks below cover the reported search, icon and subtitle problems | Observe people completing the tasks, log obstacles and retest after changes. User testing remains pending. |

## Navigation

Ctrl+1 through Ctrl+6 open Search, Library, Editor, the Translate panel, Extensions and Settings in that order. Ctrl+7 enables Dual in the open editor and Ctrl+8 opens Downloads. Ctrl+F focuses search in Search and Library and toggles **Find in cues** in the [editor](editor-buttons.md). Ctrl+S in the editor opens **Export**. Use Enter to search with a valid title and source. Escape in the unsaved exit dialog returns to the editor.

Choose **Settings → Appearance → Control size**. Standard, Touch and Compact set the base interaction height to 36, 44 and 30 logical points respectively. These are app choices. Actual hit areas vary by control and require testing. An older Compact preference remains in effect until changed.

## Source and asset checks

- The [icon sheet](../assets/fluent/README.md) contains 40 regular and six filled glyphs. Each occupied cell has a transparent two-pixel margin. The selected main destination also has a vertical marker. Selected tool and media choices have an underline.
- On the solid light and dark panel and workspace fills, the lowest calculated contrast among the primary, secondary, accent, warning and error text colors is about 6.8 to 1. The accent against the selected fill is at least 6.1 to 1. These calculations cover the palette only. They exclude composited Mica, disabled controls, poster artwork and rendered pixels.
- Rust tests cover icon bounds, solid colors, language badge contrast, interaction heights and preference migration. Check the rendered app on Windows separately.

## Windows acceptance tasks

Record the build, Windows version, DPI, theme, input device, assistive technology and outcome for each run. Include the action that failed and the expected and observed behavior. Redact personal paths and credentials from screenshots.

- [ ] At 100%, 150% and 200% scaling, compare a 420 × 460 logical window with a maximized one. Check both themes with and without Mica. Verify navigation, Settings categories, editor controls and validation details remain reachable by scrolling.
- [ ] With keyboard only, use Tab, Shift+Tab, Enter and Space. Check visible focus on the collapsed rail, filters, poster choices, expandable groups, Save and Save 2 and review. Verify that Back and Ctrl+F remain usable during subtitle lookup and late results cannot replace restored titles. Check that the exit dialog keeps focus inside and Escape preserves the draft.
- [ ] Use Narrator to identify the current destination, online switch state, top and bottom file pickers, result download, group expanded state and editor timestamps. Check that API keys remain masked. Confirm the full logical Arabic cue is announced when its preview is drawn from a texture.
- [ ] Choose German and Arabic by keyboard. Confirm Narrator announces the full names and checked states. Verify the last language cannot be unchecked. Add a third language and check the extra count. Scroll to Polish on a small screen. Filter results by **AR**, clear the filter and check that all languages return.
- [ ] In Touch mode, tap adjacent actions on a small screen. Try scrolling a long list, clearing one track and changing the selected media type. Check for accidental activation and confirm size persists after restarting.
- [ ] Try no provider, pending search, unavailable provider, zero matches and a successful result. Search the same title as Movies and TV series. With one configured source, confirm no source selector appears. With multiple sources, confirm that only configured sources are listed. Confirm only TV series offers season and episode selection. Change season and check that the previous episode filter clears. Check Specials, season packs and unclassified releases. Check that an offline session still displays all icons.
- [ ] Save German and Arabic tracks, choose **Open in Dual subtitles**, swap them and preview. Include punctuation, numbers and a multiline cue. Check the original text after export in a compatible player. The editable field still uses logical character order, with a separate shaped preview. Full bidirectional caret movement remains unverified.
- [ ] Open a Library episode and edit an SRT. Find the last cue. Check invalid timestamps, **Undo**, **Redo** and **Export → Save a copy…**. Return to Library and use **Resume** to verify the selected cue and filename.

See also the [Windows acceptance checklist](windows-acceptance.md).
