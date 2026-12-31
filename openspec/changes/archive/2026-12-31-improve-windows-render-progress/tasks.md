## 1. Offline progress

- [x] 1.1 In apps/blue/src/engine.rs and engine/output.rs separate the Windows offline stdout wait from general output polling.
- [x] 1.2 Cover buffered progress, EOF and open writers in engine/offline/tests.rs.
- [x] 1.3 Repeat the existing five cancellation series on Windows and compare progress at click entry and request. Keep failed windows in the record. See [the original series failure](../../../specs/rust-development/evidence.md#phase-417-hosted-windows-results).

## Delivery

- [x] 2.1 Checks — Run the desktop verification on applicable systems, Windows reader tests, measurement validator tests, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm the patch stays in the existing desktop scope without distribution changes.
- [x] 2.3 Review — Independently check blocking, shutdown and platform behavior, new Node requirements and expanded helper responsibilities.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` and distinguish hosted trials from hardware observations.
