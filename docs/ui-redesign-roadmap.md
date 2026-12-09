# Evidence-based UI redesign — implementation plan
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

Update foundation: public unauthenticated release discovery, stable default, opt-in development channel, embedded CI commit/run identity. No release publication or automatic installation until security clearance and rollback validation.

Development testing: pushes to the active redesign branch now produce a Windows x64 test artifact (portable executable, installer, SHA-256, Cargo.lock and build metadata) after successful audit/check/tests. Other feature branches retain opt-in executable builds. Artifacts are test builds, not approved releases or updater publications. The existing security clearance gate remains in effect.
