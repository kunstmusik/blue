## 1. Project Messages

- [x] 1.1 Separate successful load warnings in project.rs and prepare independent Output state in panels.rs.
- [x] 1.2 Add the nonmodal warning count and explicit reveal in the owning workbench. Preserve log commands and focus.
- [x] 1.3 Cover clean, migrated, recovered, failed and reverted loads, competing windows, stale actions, keyboard, copy, clear and constrained zoom in desktop tests.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check desktop scope and no changed dependencies, assets or notices.
- [x] 2.3 Review — Independently review stale state, focus, copy isolation and no new Node requirements or expanded helper responsibilities. Resolve findings and rerun checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with checks, platform coverage and remaining gaps.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI at normal and constrained sizes with matching theme, project, display scale and zoom. Record differences.
