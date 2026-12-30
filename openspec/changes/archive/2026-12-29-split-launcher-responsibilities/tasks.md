## 1. Launcher boundaries

- [x] 1.1 Separate Handle admission and Player coordination from shared session status. Preserve public paths and stale target checks.
- [x] 1.2 Separate startup preparation and worker dispatch. Reuse refresh barriers and preserve fallback, handoff, stop and teardown order.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test engine::server::launcher::`, compare discovery including ignored cases, run the ten selected paced null engine cases and complete the desktop integration checks.
- [x] 2.2 Licensing — Verify existing license scope, notices and unchanged package dependencies.
- [x] 2.3 Review — Review independently for visibility, cancellation, fallback and ordering changes. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` with results and limitations.
