## Electron UI reference

The Phase 259a screenshot comparison at 801c6e296 plus the Live changes uses rust/fixtures/blue-live-pattern.blue and the first Pulse. Local Electron app sources match ecbd0b403, including packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx and packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PatternObjectEditor.tsx. The matched captures use the dark theme on macOS at 2×. The Beats and subdivision controls sit above the row list and step grid. The row name and score are below their divider. Preserve the existing type sizes, tab order, button icons and disabled Test action. At 1200 × 768 and 100% both editors show the row, steps and note text. At 900 × 650 and 120% Electron opens Score Object Editor high enough to show the note text and just one Live row. GPUI shows two Live rows and the Pattern grid, with the note text initially below the split viewport. Keyboard focus must be visible without requiring a wheel. The source remains in the same shared editor.

## Decisions

Retain the user's dock layout, split minimums and divider targets. Keep the Pattern viewport as the owner of overflow. Respond once to a valid change of focus. Redraws and ordinary text edits must not take scroll control back. Scroll only as far as needed on each axis. In a narrow frame the complete field can be wider than the viewport. Reveal the caret on any oversized axis. Preserve grid navigation, target validation, input composition and the outer scroll path when inner content reaches its limit. Do not use focus to commit a draft, start playback, change history or write preferences. Dropping or replacing the active view must leave no stale reveal.

## Constitution and license review

Original Rust and GPUI tests under the current GPL-3.0-or-later scope. Reviewed LICENSING.md and the existing desktop manifest. No new code from reference applications, dependencies, assets, generated data, notices, packaging, native services or Node requirements.
