## 1. User library

- [x] 1.1 Add optional host configuration, validate before launch, send both paths and isolate Blue Live sessions.
- [x] 1.2 Apply, reset and cancel the Scripts preference and snapshot it at activation without granting execution.
- [x] 1.3 Test cancellation, missing paths, project isolation and authorized imports with conflicting modules.

## Delivery

- [x] 2.1 Checks — Run focused host and GPUI tests, `pnpm rust:ui:verify`, formatting and OpenSpec validation.
- [x] 2.2 Licensing — Verify unchanged dependencies, imports, packaging and notices.
- [x] 2.3 Review — Independently review grant isolation, path handling, cancellation and failed sessions. Resolve findings and rerun checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI settings screenshots and record differences.
