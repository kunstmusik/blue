## 1. Implementation

- [x] 1.1 Capture the Electron source views and compare their interactions.
- [x] 1.2 Add portable operations with native and WASM round trips, generated CSD and table reservation tests.
- [x] 1.3 Register the three panes, shortcut routes, editor modes, history and draft handling.
- [x] 1.4 Check new and restored projects, float and focus behavior, cancellation and dirty-state transitions.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences.
