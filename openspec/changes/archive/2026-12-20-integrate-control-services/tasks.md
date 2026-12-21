## 1. Implementation

- [x] 1.1 Add opt-in OSC and MCP sections to Settings with explicit start and stop, preferred port, effective status and diagnostics.
- [x] 1.2 Route Electron OSC Score and Blue Live addresses through committed workbench commands.
- [x] 1.3 Provide an authenticated loopback MCP endpoint with session-only credentials and a read-only project summary. Never evaluate project code, write files or edit documents on an inspection request.
- [x] 1.4 Verify invalid input, unavailable projects, transport behavior, shutdown and restart in isolation.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify component terms and dependency scope.
- [x] 2.3 Review — Resolve independent review findings and retest affected paths.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI renderer captures at both sizes and distinguish native UI.
