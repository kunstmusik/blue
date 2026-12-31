## Implementation

- [x] 1.1 Add names, roles, keyboard activation and focus feedback to presets and selectable lines.
- [x] 1.2 Verify keyboard traversal and activation in rendered tests, including unchanged state during traversal.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original code in the existing license scope and unchanged inventories.
- [x] 2.3 Review — Resolve independent review findings and rerun affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/desktop-workbench/evidence.md` and update inventory and roadmap.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of keyboard focus, distinguishing simulated accessibility from physical assistive technology. [Compared preset and line focus](../../../../apps/blue/audit/dialogs.md#keyboard-line-focus) at 1×. Physical input and screen reader checks remain separate.
