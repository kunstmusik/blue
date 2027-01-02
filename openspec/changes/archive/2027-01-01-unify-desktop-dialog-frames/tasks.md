## 1. Implementation

- [x] 1.1 Apply shared dialog defaults and remove duplicate styling while preserving editor layouts.
- [x] 1.2 Distinguish primary actions and check rendered behavior.

## Delivery

- [x] 2.1 Checks — Run focused `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check unchanged dependencies and notices against the design.
- [x] 2.3 Review — Independently review integrated changes, resolve findings and rerun checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and parity inventory.
- [x] 2.5 Visual — Compare matched desktop screenshots including constrained dialogs. Repeat the macOS Sine ruler editor at 2× in dark mode at 1200×768 at 100% and 900×650 at 120% after the Phase 389 title change. Phase 388 paired MIDI Import only. [Compared at 1× and native 2×](../../../../apps/blue/audit/dialogs.md#dialog-actions-at-2).
