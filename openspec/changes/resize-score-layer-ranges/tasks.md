## Implementation

- [ ] 1.1 Inspect the Electron sources and tests in design.md and capture the running baseline before implementation with two differently sized rows, a Track and a fixed Pattern row.
- [ ] 1.2 Extend blue-data score/layers.rs with atomic heights and default changes. Test 21, 22, 198, 220, 660, 661, mixed and default resets plus exact inverse representations.
- [ ] 1.3 Implement scoped menus, keyboard, wheel and handle previews in timeline/layer_controls using drag.rs. Check alignment and independent clamping, reversed drags, fixed rows, zoom conflicts, detached menus and a late release after cancellation.
- [ ] 1.4 Exercise public edits through project/operation.rs, rust/js/types.test.ts and native, Node WASM and Chromium comparisons with live TypeScript. Reject unknown fields, positional input and private restores.
- [ ] 1.5 Check one labeled commit, undo to clean, redo, branching, rejected and no-op edits preserving redo, stable identities, pending drafts, save failure, XML reload, CSD and playback reconciliation.
- [ ] 1.6 Compare selected handle drag with single-row keyboard and wheel actions. Check Down/Up ±1, Shift ±10, Home/End, Enter/Space, typing and transport isolation, modifier arbitration and no zoom during drag.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [ ] 2.2 Licensing — Confirm original GPL work, preserved notices and unchanged distributions.
- [ ] 2.3 Review — Obtain independent adversarial review of integrated stale and failure paths, dependencies, Node launch sites and helper scope. Resolve findings and rerun checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` and the parity inventory with measured results and unverified platforms.
- [ ] 2.5 Visual — Compare matched running Electron and GPUI captures at both sizes and zoom levels. Record geometry, theme, focus, disabled states, interactions and intentional differences.
