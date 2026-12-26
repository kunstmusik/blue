## Implementation

Extend apps/blue-gpui/src/workbench/docking_test.rs with two project windows and the 212a panel matrix.

- [ ] 1.1 Record the running Electron baseline for floating command ownership in design.md before implementation.
- [ ] 1.2 Exercise reveal from another frame, Float Group, Dock, fullscreen restore and Reset Windows. Verify one panel instance and unchanged project history. Compare normal and constrained display bounds.
- [ ] 1.3 With unsaved text in one project trigger Save As and close from its floating frame. Cancel, check prompt owner, draft and focus, then complete save. Check stale callbacks after close. Track real multiple-display restore separately.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready verify-floating-command-ownership` before archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states.
