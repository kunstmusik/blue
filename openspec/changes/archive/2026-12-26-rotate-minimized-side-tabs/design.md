## Context

At `bce60d4a8`, `apps/blue-gpui/src/workbench/rail.rs` already stacks side buttons with vertical scrolling. In `Workbench::edge_rail` (lines 120–218), each button takes only 27 units of height and truncates a horizontal string. `side_label` (line 363) substitutes Prop, Edit and Out. The [Phase 162 design](../archive/2026-12-21-align-score-and-dock-defaults/design.md) documents this compromise. Extend the current bottom and slideout contract while preserving those surfaces.

## Electron UI reference

At `bce60d4a8`, see `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx` lines 690–717, `packages/blue-app/src/renderer/components/workbench/AuxiliaryRail.tsx` and `packages/blue-app/src/renderer/styles/index.css` lines 565–727. Each edge starts with an upright restore icon followed by the ordered auxiliary labels. Side buttons use vertical-rl, uppercase, 0.16 em spacing, bold Subheadline and 108 px minimum height with 10 px vertical padding. Latin labels read down the left and up the right due to an additional 180° rotation on the right. The rail has a 4 px gap, 8 × 4 px vertical and horizontal padding, an inner border and vertical overflow. The dark theme uses muted text, brighter hover and a highlighted active outline.

The [docking capture record](../archive/2026-12-18-extend-workbench-docking/design.md) at `21c52466c` observed 40 px sides, 36 px bottom, active blue edges and slideout overlays on macOS with a disposable `examples/soundObjects/pianoRoll.blue`, dark theme, 1200 × 768 and 900 × 650 content, 2× display and 100% zoom. This historical comparison does not verify the fix. Before code changes, inspect fresh Electron and current GPUI captures under those conditions plus increased zoom, with both sides minimized, overflow and one active slideout. Repeat after implementation and record revisions, scale, exact zoom, panel order and differences.

## Goals / Non-Goals

Make each minimized panel identifiable along its own edge. Preserve the existing vertical order on both sides. Leave bottom dimensions, group restore icons, dock tabs, overlays, persisted layouts and project state alone.

## Decisions

- Use the existing `rail_label` mapping. Render a single rotated line inside a real nonshrinking button. Keep the control axis aligned, with one rectangle for background, clipping, hover, focus, pointer and accessibility. Keep `chrome_button`, full title tooltip and accessible name, expanded state, semantic colors and existing disabled and focus behavior. Use GPUI Body semibold (Roboto 13/16 at 100%) for controls per the typography guide, documenting the difference from Electron’s denser face. Verify uppercase and spacing against the captures.
- Measure the displayed run at the resolved font and zoom. Allow at least 108 scaled units and enough length for advances, padding and borders. Preserve `dock_height_and_rail_size` side clamps, scroll each side independently and keep the last item reachable. Recompute when label, edge, viewport, zoom or scale changes. Keep the restore action upright and the bottom rail’s horizontal scrolling.
- Keep `Workbench` responsible for activation and `presentation.rs` responsible for parking and restoring existing panes. Preserve the window ownership check and panel ID dispatch. Dismissal, pinning, move after restore, group zoom and reset must clear stale presentation without consuming unrelated clicks. No new gesture, persisted orientation, project mutation or asynchronous owner.

## Risks / Trade-offs

Pinned gpui-kit 1.0.0 uses gpui 0.3.0. In its `src/window.rs`, `Window::paint_glyph` takes no rotation and ordinary glyph sprites use an identity transform. The SVG rotation facility in `src/elements/svg.rs` does not rotate a text child or its hit box. First prove a small label-only rendering path with the bundled font and existing facilities at both orientations and display scales. Verify clipping, antialiasing and theme state changes. Review any additional dependency or platform requirement before adopting it. Stacked letters, short codes or horizontal ellipses would leave the defect unresolved.

## Constitution and license review

Original presentation and test work in the existing GPL-3.0-or-later GPUI scope. Electron is a behavior and layout reference. Reuse existing fonts and icons. Use the existing locked ttf-parser crate directly. No new packages, Node services, native bindings, third-party assets or notice changes. Shared GPUI behavior applies on macOS, Linux and Windows. Record missing platform checks separately. No change to host grants, XML, history or playback ownership.

## Rendering feasibility

Pinned GPUI 0.3.0 uses a separate SVG font database. Test a vertical SVG view box with outlines from the bundled Roboto face via the already locked and inventoried ttf-parser 0.25.1 (MIT or Apache-2.0) before adopting a direct dependency. Measure advances, track the letters and use an upright, focusable Kit button, clipping the artwork to its target. Prefer one scroll handle per edge. Validate the direct dependency declaration, asset provenance and both inventories if selected. A source check does not establish glyph quality.

## Chosen rendering path

Use [ttf-parser 0.25.1](https://github.com/harfbuzz/ttf-parser/tree/v0.25.1) for glyph outlines and advances in the desktop rail. The crate is dual licensed under MIT or Apache-2.0. It was already locked and listed in the desktop inventory, and the Apache-2.0 text is already shipped. Only the app's direct edge changes. Use the existing bundled Roboto Bold, the available face above semibold, for the fixed uppercase Latin display names at Body size. Preserve the full title as the accessible name and tooltip. This artwork is for these fixed labels only. It is not a general text renderer. Keep bottom labels, the surrounding Kit control and the window's scaled units on the existing paths.
