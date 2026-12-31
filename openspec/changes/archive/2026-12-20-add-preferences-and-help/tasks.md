## 1. Implementation

- [x] 1.1 Open a single Settings window with Cmd/Ctrl+Comma, section navigation, Reset Panel, Cancel and Apply.
- [x] 1.2 Persist validated new-project author, mixer, realtime and disk audio defaults and playback follow outside project files. Preserve existing sessions and the Electron profile.
- [x] 1.3 Show About Blue with runtime and licensing details and provide Blue Manual with an explicit missing-manual diagnostic.
- [x] 1.4 Exercise invalid input, cancel, reset, restart, subsequent new projects and menu routing.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify component terms and dependency scope.
- [x] 2.3 Review — Resolve independent review findings and retest affected paths.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI renderer captures at both sizes and distinguish native UI.
