## 1. Desktop launch

- [x] 1.1 Implement caller-relative paths, local file URIs, independent launch diagnostics and project-scoped grants in apps/blue-gpui/src/launch.rs and main.rs.
- [x] 1.2 Generate whole-score disk CSDs without the UI, preserving source bytes and refusing existing or competing output.
- [x] 1.3 Exercise mixed inputs, grant rejection, Java options, disk content and failure cleanup in launch/tests.rs.
- [x] 1.4 Cover output parent validation, grant and alias checks, bare Windows drives and startup recovery sequencing in launch/tests.rs.
- [x] 1.5 Use the dedicated probe in apps/blue-gpui/packaging/stage.sh and .github/workflows/appimage-compat.yml. Keep invalid switches as a separate regression.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test launch::`, test the binary against rust/fixtures/sine.blue and run the locked desktop checks. Verify the staged desktop, uploaded AppImage and extracted AppRun where available. Record Windows and Linux verification gaps.
- [x] 2.2 Licensing — Verify unchanged GPL scope, dependency graph and notices.
- [x] 2.3 Review — Independently review URI boundaries, competing writes, grant isolation and absence of new Node requirements or expanded helpers. Resolve findings and rerun checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
