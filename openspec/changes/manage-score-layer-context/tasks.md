## Implementation

- [ ] 1.1 Inspect the Electron sources and tests in design.md and capture the running baseline before implementation with two same-name nested owners, a linked Track, a Pattern group and an empty group.
- [ ] 1.2 Extend blue-data score/structure/layout.rs for nested insertion and push. Validate complete removal plans before changes. Test empty-group choices, a protected last target and restored child keys, mixer and Clips links.
- [ ] 1.3 Wire timeline/structure.rs and layer_controls to header and spacer actions with explicit confirmation counts, retained selection, keyboard dismissal, same-name navigation and protected disabled states. Test color propagation separately from the row swatch.
- [ ] 1.4 Exercise public edits through project/operation.rs, rust/js/types.test.ts and native, Node WASM and Chromium comparisons with live TypeScript. Reject unknown fields, positional input and private restores.
- [ ] 1.5 Check one labeled commit, undo to clean, redo, branching, rejected and no-op edits preserving redo, stable identities, pending drafts, save failure, XML reload, CSD and playback reconciliation.
- [ ] 1.6 Check header source access on same-name GenericScore and non-Generic rows, including reordered and removed rows. Record unsupported editors explicitly with a visible reason and follow-up.
- [ ] 1.7 Test immediate items and Pattern source recoloring, unchanged descendants and neighboring selected rows, same-color no-op preserving redo and unsupported final target rejecting the entire batch. Verify one undo restores distinct original colors.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [ ] 2.2 Licensing — Confirm original GPL work, preserved notices and unchanged distributions.
- [ ] 2.3 Review — Obtain independent adversarial review of integrated stale and failure paths, dependencies, Node launch sites and helper scope. Resolve findings and rerun checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` and the parity inventory with measured results and unverified platforms.
- [ ] 2.5 Visual — Compare matched running Electron and GPUI captures at both sizes and zoom levels. Record geometry, theme, focus, disabled states, interactions and intentional differences.
