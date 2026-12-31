## Implementation

- [x] 1.1 Give blue-data an explicit file version and separate the CSD label. Register the two historical upgrades and separate structural and reusable loader responsibilities.
- [x] 1.2 Pin registry integrity, historical inputs and canonical reload, malformed replacement and expected diagnostics in ordinary tests with live reference comparisons.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm spec:check`, `pnpm lint` and `git diff --check`.
- [x] 2.2 Licensing — Check original code, fixtures and unaffected notices.
- [x] 2.3 Review — Obtain independent review of order, version drift, data loss, new Node requirements and expanded helper responsibilities. Rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and run `pnpm spec:ready register-project-xml-upgrades` before archive.
