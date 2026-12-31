## Why

Minimizing a left or right dock group leaves short horizontal buttons in a narrow column. Panel names become ambiguous or clipped while vertical space goes unused. Phase 245 corrects the horizontal abbreviation choice recorded in Phase 162.

## What Changes

- Rotate readable minimized tab labels along each side in Electron’s direction and give each button the vertical space its label needs.
- Keep the rail scrollable, preserve panel identity and input behavior, and leave bottom tabs, docked tabs and slideout headers horizontal.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Extend the collapsed rail label requirement to both sides, including overflow and interaction geometry.

## Impact

GPUI workbench presentation and regression tests only. The app directly uses ttf-parser 0.25.1, already in the locked desktop graph, for label outlines. No additional crates or changes to project data, saved layout format, history, engine or portable libraries.
