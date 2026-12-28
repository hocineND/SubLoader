# SubLoader UI design system

Development guidance adapted from [UI UX Pro Max](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill), specifically its SKILL.md, quick-reference and pro-rules. This is a native egui application; web/mobile framework-specific rules are not runtime requirements. No external skill scripts are executed or shipped.

## Surface hierarchy
- Primary navigation: a distinct rail; unselected navigation buttons are borderless in expanded and collapsed modes.
- Secondary navigation: part of the workspace, transparent with no full-height divider or separate fill.
- Workspace: shared theme background or native Mica Alt; toggling Mica must not change geometry.
- Cards: shared surface helper, 8-point radius, 10/8-point padding. Reserve borders for actual cards and controls, not decorative nested navigation panels.
- Selection and hover: use theme states; keyboard focus must be visible, icon-only controls must have descriptive accessibility labels.

## Density and responsive behavior
- Keep 34-point normal desktop control height and compact density preference. Touch suitability needs separate manual testing; do not claim mobile 44-point target compliance.
- Left-align text, keep release names copyable, right-align row actions. Use uniform gaps and widths; wrap filters and adapt grid columns to content width.
- Preserve user-selected theme and layout. Avoid decorative animations and additional runtime dependencies.

## Review checklist
- Inspect every workspace in Light, Dark and System with Mica on/off and fallback.
- Test minimum size, maximized, sidebar collapsed, 100/150/200% DPI, long filenames and translations.
- Check keyboard focus, activation, screen reader names, contrast and disabled/selected/hover states. Target WCAG AA text contrast; validate actual rendered combinations.
- Ensure progress, failure and cancellation states remain visible and meaningful; verify no horizontal overflow.
- Do not claim visual or accessibility acceptance based solely on CI. Record manual outcomes in the acceptance checklist.
