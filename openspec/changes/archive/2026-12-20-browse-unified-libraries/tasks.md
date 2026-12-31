## 1. Implementation

- [x] 1.1 Record source and screenshot references for both panels. Register stable keys and menu routing including F4.
- [x] 1.2 Expose the project definition projection from blue-data and verify save and revision stability.
- [x] 1.3 Implement worker-backed user browsing, search and preview, stale reply guards and empty states in the workbench.
- [x] 1.4 Exercise dock, float, navigation, selection and load failures on disposable profiles.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm rust:libraries:test`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the docked, constrained and floating views and record any differences.
