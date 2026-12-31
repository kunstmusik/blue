## Implementation

- [x] 1.1 Verify Java aliases against prior writers. Update the shared instrument and object readers with native and WASM reload and rejection checks.
- [x] 1.2 Update shared BSB metadata and widget conversion in blue-data. Compare project and standalone shapes with the TypeScript reference.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm spec:check`, `pnpm lint` and `git diff --check`.
- [x] 2.2 Licensing — Review behavior sources, synthetic XML and unchanged distribution notices.
- [x] 2.3 Review — Independently review alias conflicts, field and script retention, refusal atomicity, Node requirements and helper responsibilities.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` with reference results and run `pnpm spec:ready migrate-legacy-widget-and-script-xml`.
