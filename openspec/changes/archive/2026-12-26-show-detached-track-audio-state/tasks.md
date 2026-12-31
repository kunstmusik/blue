## 1. Establish the baseline

- [x] 1.1 Record the Electron captures and source observations in design.md. Confirm Phase 206 admission, close cancellation and host evidence. Recheck the integrated Phase 255a schedule.
- [x] 1.2 In apps/blue-gpui/src/workbench/track_instrument/tests/apply.rs reproduce the displayed status for committed B over sounding A with draft A, and draft C during and after a refusal of B. Assert editor presentation separately from committed Player status.

## 2. Show the correct source

- [x] 2.1 Add a read-only scheduled Track projection comparing visible, pending and confirmed bodies with a separate busy guard. Test rollback, unchanged retry, replaced owner and unavailable versus known unsupported passes.
- [x] 2.2 Present persistent status and disabled reasons in the detached header. Test dismissal, keyboard and mouse, IME, pending C against successful and failed B, and local undo. Assert one request and no new history or XML from observation.
- [x] 2.3 Exercise Save, undo to the sounding version, redo, frame close and reopen, cancellation, Stop, replay and late receipts. Preserve existing Track and Orchestra tests. Verify the held-note and later-attack contract against existing evidence or an explicitly enabled silent engine run.

## Delivery

- [x] 3.1 Checks — Run focused `pnpm rust:ui:test track_apply`, related Phase 255a regressions, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files and separate runtime and platform coverage.
- [x] 3.2 Licensing — Verify the integrated change adds no dependencies, Node responsibilities, assets or notice obligations.
- [x] 3.3 Review — Independently review stale frames, draft and committed identity, busy admission, rollback, cancellation and platform gaps. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/electron-parity.md` and `openspec/roadmap.md` with the tested scope, cross-reference to existing host evidence and remaining limits.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots of detached editors, including focus, narrow layout, busy, refusal, correction and unavailable states. Record intentional differences and unverified conditions.
