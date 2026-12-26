## Implementation

- [ ] 1.1 Inspect the Electron sources and tests in design.md and capture the running baseline before implementation with two same-name source rows, active and empty cells and a separate object clipboard.
- [ ] 1.2 Implement a session-local pattern clipboard and pure offset mapping near workbench/timeline/structure.rs after 201a. Test missing rows, duplicates, overflow, no-op paste, last-row clipping and project replacement.
- [ ] 1.3 Connect the pattern menu and focused shortcuts to 201a operations. Verify disabled items, source editor identity, copy without history, failed cut retaining old clipboard, paste after undo and isolation from text and object commands.
- [ ] 1.4 Check one labeled commit, undo to clean, redo, branching, rejected and no-op edits preserving redo, stable identities, pending drafts, save failure, XML reload, CSD and playback reconciliation.
- [ ] 1.5 Compare header Edit Sound Object and Properties on empty and active cells of same-name GenericScore and non-Generic rows. Record unsupported editor deferrals. Check far paste, cut, delete and undo update the Phase 201a scroll extent and empty-row encoding.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [ ] 2.2 Licensing — Confirm original GPL work, preserved notices and unchanged distributions.
- [ ] 2.3 Review — Obtain independent adversarial review of integrated stale and failure paths, dependencies, Node launch sites and helper scope. Resolve findings and rerun checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the parity inventory with measured results and unverified platforms.
- [ ] 2.5 Visual — Compare matched running Electron and GPUI captures at both sizes and zoom levels. Record geometry, theme, focus, disabled states, interactions and intentional differences.
