## Scope and ownership

Extend apps/blue-gpui/src/workbench/offline/tests/authoring.rs and the Phase 178 Welcome workflow with one disposable composition.

Use UI commands from New Project. Place a PianoRoll within a nested PolyObject and a PatternObject on a sibling layer. Use a controllable instrument, an assigned automation line, a tempo change and one relative WAV on a Track. Keep originals, exchanged copies and expected authored values separate. Compare semantic targets after reload, never process-local keys.

Include a meter change, reorder a layer and group, undo and redo a note and a layer edit, then undo to the saved state. Record any blocked step, especially Electron placement in a nested PianoRoll. Keep typed setup distinct from UI actions.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Pair Welcome, nested Score selection, pattern step, assigned curve, tempo point and reopened media states. Mark any setup that bypasses a control.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.
