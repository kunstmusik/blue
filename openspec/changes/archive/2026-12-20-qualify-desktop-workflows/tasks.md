## 1. Implementation

- [x] 1.1 Report unsupported managed playback platforms before engine or ZeroMQ discovery. Keep standalone CSD and offline render paths independent.
- [x] 1.2 Exercise locked GPUI builds and focused headless workflows on Linux and Windows CI in addition to the existing macOS suite.
- [x] 1.3 Run the cumulative authoring and null playback scenario against the local engine, verify the packaged notices and document the remaining physical and release checks.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify component terms and dependency scope.
- [x] 2.3 Review — Resolve independent review findings and retest affected paths.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — No visible change. Platform checks and diagnostic precedence do not affect presentation.
