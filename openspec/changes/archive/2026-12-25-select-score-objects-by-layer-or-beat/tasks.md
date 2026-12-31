## Implementation

- [x] 1.1 Inspect the Electron sources and tests in design.md and capture the running baseline before implementation with a Sound layer, interleaved Track items around beat 4 and an empty nested view.
- [x] 1.2 Add a pure selection query near timeline/structure.rs and test inclusive edges, crossings, a zero-length item at the boundary, equal starts, typed clip targets, offscreen rows and empty results.
- [x] 1.3 Bind both blank-area menus to the captured unsnapped beat and editor handoff. Verify scroll, zoom, navigation, focus, rejected drafts and stale callbacks. Assert unchanged XML, revision, dirty state, undo/redo, playback and clipboard.
- [x] 1.4 Use a Track with equal-start clip/object/clip interleaving and an unresolved clip. Assert slot order, boundary eligibility and editor targets.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [x] 2.2 Licensing — Confirm original GPL work, preserved notices and unchanged distributions.
- [x] 2.3 Review — Obtain independent adversarial review of integrated stale and failure paths, dependencies, Node launch sites and helper scope. Resolve findings and rerun checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the parity inventory with measured results and unverified platforms.
- [x] 2.5 Visual — Compare matched running Electron and GPUI captures at both sizes and zoom levels. Record geometry, theme, focus, disabled states, interactions and intentional differences.
