## 1. Project audio lookups

- [x] 1.1 Group independent AudioFile browse and missing-audio discovery tokens. Centralize replacement, matching completion, retirement and drop while retaining scope validation and repair handoff.
- [x] 1.2 Exercise competing lookups, stale callbacks, cancellation and cleanup. Recheck existing picker, revision, modal, startup and history coverage.

- [x] 1.3 Verify same-folder regrant, stale worker rejection, abandoned delivery, revoked staging and cleanup before publication across the shared import path.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test audio_lookups`, `pnpm rust:ui:test missing_audio`, `pnpm rust:ui:test audio_file_`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify unchanged dependencies, provenance, notices and distribution.
- [x] 2.3 Review — Independently review ordering, cancellation, handoff and stale replies. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/rust-development/evidence.md`.
