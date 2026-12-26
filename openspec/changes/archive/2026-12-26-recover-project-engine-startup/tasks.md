## 1. Pre-admission recovery

- [x] 1.1 Classify pre-request failures, verify retirement and bound retries per initial Play.
- [x] 1.2 Connect owner-scoped native prompts, status and copyable diagnostics. Reject stale replies.
- [x] 1.3 Test cancellation, failed retry, transient startup, admission exclusions and stale requests.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Rechecked original Rust scope, notices and dependencies. No new Node requirements or helper responsibilities.
- [x] 2.3 Review — Independently review cancellation, retirement, platform gaps, admission exclusions and Node dependency boundaries and rerun affected checks.
- [x] 2.4 Evidence — Record results in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched screenshots of native error and diagnostic prompts across Electron and GPUI.
