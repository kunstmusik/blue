## 1. Preserve meter-relative tempo changes

- [x] 1.1 Confirm live TypeScript behavior and Java references, reproduce current Rust failure, and record elapsed-time limitations.
- [x] 1.2 Retain valid musical coordinates in private tempo settings and canonical XML. Reject conflicts, invalid meter positions, unexpected fields and ambiguous clocks.
- [x] 1.3 Resolve meter changes before publication and preserve unchanged positions across beat-only replacements. Verify inverse replay, no-op and rejection.
- [x] 1.4 Exercise live TypeScript versus native and both WASM targets on rising and falling ramps, disabled maps, fractional positions, change, save, reload and both CSD profiles.

## Delivery

- [x] 2.1 Checks — Run focused score timing tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect all new files.
- [x] 2.2 Licensing — Confirm original work, unchanged notices and no additional assets, dependencies or packaging requirements.
- [x] 2.3 Review — Independently review stored coordinates, rejection and replay, wire compatibility, dependency boundaries and real comparison evidence. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, `openspec/specs/project-editing/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md. Keep elapsed units and GPUI authoring open. Run `pnpm spec:ready retain-musical-tempo-positions` before archive.
