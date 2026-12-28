# SubLoader UI roadmap

## Milestones

The [project roadmap](roadmap.md) defines the acceptance tests for each version.

| Target | Where the change appears | What to check |
| --- | --- | --- |
| 1.0.0 | Search, Tools and Settings | Validate the existing [keyboard, touch and accessibility changes](ui-accessibility.md) on Windows. |
| 1.0.1 | Search and subtitle download history | Distinguish active, failed, cancelled and saved downloads. Offer Cancel, Retry and Open folder when applicable. |
| 1.0.2 | Search → Save 2 and review and Dual subtitles | Show the selected pair, unmatched files and timing corrections before export. Keep manual track selection available. |
| 1.0.3 | Search results | Explain the ranking and show provider availability without hiding usable matches. |
| 1.1.x | Translate and Dual subtitles | Check model selection, download progress, language choices, matching feedback and cancellation at desktop and touch sizes. |
| 1.2.0 | Extensions and [browser popup](browser.md) | Check file selection, player choice, timing, RTL punctuation and fullscreen playback. |
| 1.3.0 | Search and [title details](../POSTERS.md) | Browse popular titles, combine filters and return from results with the original gallery intact. |

## Current development branch

The [navigation map](README.md) covers all seven destinations. [Search and export flows](user-flows.md) show how poster selection, direct searches and manual pairing work. Windows keyboard, touch and playback checks remain open.

## Original redesign plan

Baseline: a46f795, v1.0.0 candidate, before redesign. Windows runtime measurements remain uncollected.
References: Microsoft Windows design https://learn.microsoft.com/windows/apps/design/ ; ISO 9241-110 and 210 public descriptions https://www.iso.org/standard/75258.html and https://www.iso.org/standard/77520.html ; W3C WCAG2ICT https://www.w3.org/TR/wcag2ict-22/ ; Nielsen heuristics https://www.nngroup.com/articles/ten-usability-heuristics/.
No formal conformity claim.
1. Interaction foundation: separate typed search/download results and feedback, debounce preferences, repair repository URLs, shared control tokens. Accessibility bridge verification pending.
2. Persistent search, advanced filters, language picker, unified adaptive result rows, grouping/cache/virtualization, incremental provider search and cancellation.
3. Download receipts, partial completion, retry and destination actions, bounded task activity.
4. Consolidated navigation, task-oriented tools, safe editor interaction, library readiness, discovered translation engines and settings.
5. Adaptive shell, theme/contrast/keyboard/DPI refinement.
6. Windows user testing, Narrator, performance baselines and regression checks, security clearance.
Targets: repeat search title plus submit, one action to download with configured folder, no clipped controls, all core tasks keyboard-operable, local filter under 100ms at supported limits, ordinary interaction under 50ms, no material startup/idle regression, executable growth ideally <=5%. Measure rather than assume.
Phase 1 initial batch: no new dependencies. Search and download have independent receivers and feedback; one download at a time; library/settings mutation remains guarded while either is active. Search and download cancellation, structured per-provider status, full accessibility and global activity UI are later tasks. Existing release gate remains intact.

Batch 2: persistent search area, explicit Search action, optional advanced fields, bounded typed season/episode, removable filter summaries, Ctrl+F on Search, multi-select popup stays open, AccessKit feature enabled and switch focus/state metadata. Windows Narrator and measured binary impact remain unverified. Existing four result modes intentionally remain until the unified result component is implemented. No full executable build requested in this commit.

Batch 3: replace four layouts with adaptive virtualized rows and optional season grouping. Cache searchable text and classification on result arrival; rebuild flattened rows only when filters or expansion change. Old layout preference is ignored safely; existing compact setting remains. Full keyboard tree navigation, wide metadata columns, provider streaming/cancellation and Windows visual validation remain pending.

## Updates and Windows testing

Settings → About offers manual checks and verified downloads for eligible Stable or Development releases. Installation remains manual. The [distribution checklist](update-distribution.md) explains how a reviewed Windows CI artifact becomes a release.
