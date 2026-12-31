## 1. Implementation

- [x] 1.1 Preserve the shared Electron SQLite contract across supported resource edits and XML exchange and refuse recovery during active use.
- [x] 1.2 Compare exported artifacts through Electron and the GPUI repository helper on disposable profiles. Test a concurrent write, a stale edit, active recovery refusal and subsequent reopening.

## Delivery

- [x] 2.1 Checks — Run the focused scenarios, affected workspace checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm dependency scope, existing provenance and distribution obligations.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched captures for affected views or document why no screenshots change.
