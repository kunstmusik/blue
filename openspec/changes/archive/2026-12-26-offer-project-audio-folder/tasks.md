## 1. Project opening

- [x] 1.1 Order optional audio authorization after recovery and CSD review. Keep read-only, unsaved and unrelated projects silent.
- [x] 1.2 Validate a folder on a worker, refresh session media and run existing discovery. Support manual retry and reject stale requests.
- [x] 1.3 Exercise GUI Open, cancellation, failure, project replacement, repair and undo with disposable media.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test missing_audio` and locked desktop verification.
- [x] 2.2 Licensing — Verify existing dependencies, notices and independent host permissions.
- [x] 2.3 Review — Review integrated changes independently and resolve findings.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with verification and limits.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI repair presentation and document the native permission step.
