## Scope and ownership

Compare apps/blue-gpui/src/workbench/timeline.rs score_wheel and zoom_at with Electron and document the persistence decision.

Electron checks height before horizontal zoom. GPUI distinguishes precise Ctrl deltas on non-Mac platforms around 50 px. Test the actual ordering including direction reversals, Shift, Alt and layer resize. Keep current transient behavior during qualification. Any persistence change needs a separate typed ProjectHistory delta, undo, redo, savepoint, compatibility and bidirectional reopen tests.

Prove zoom actually changes before checking its pointer anchor. Exercise cumulative precise Ctrl deltas below, at and above 60 px, including three 20 px events, direction reversal and a canceled resize. Keep the 50 px non-macOS event classification check separate.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/renderer/components/workbench/panels/score/useScoreWheelZoom.ts. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Pair identical ruler ticks, pointer position, layer boundaries and follow control before and after each gesture. Compare height and horizontal scale independently.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.

## Recorded reference

Electron used targets.blue in a muted dark window at 1200 × 768 and 900 × 650. Before changing GPUI, the comparison captured the beat beneath the pointer and watched row height, Follow and the saved zoom value through a series of synthetic wheel events. See the [paired observations](../../specs/desktop-workbench/evidence.md#phase-213-simulated-macos-score-gestures).
