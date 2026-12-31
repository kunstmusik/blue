## Implementation

- [x] 1.1 Reproduce the original load and repeat-save problem for named control lines. Compare Java fixed behavior and the TypeScript writer.
- [x] 1.2 Adjust placement.rs and line-object.ts. Exercise project and resource inputs, malformed fields, copy, ordinary placement edits, inverse replay, restricted public properties and clipped generation.

- [x] 1.3 Exercise empty name and varName inputs, competing identities, stable CSD and the WASM property edit boundary.

## Delivery

- [x] 2.1 Checks — Run the focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm unchanged licensing, dependency inventory and notices.
- [x] 2.3 Review — Obtain independent adversarial review of the owner checks, save stability, rendering, tests, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and migration tracking with findings and limitations. Run `pnpm spec:ready retain-named-line-timing` before archive.
