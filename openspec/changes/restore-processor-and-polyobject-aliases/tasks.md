## Implementation

- [ ] 1.1 Normalize supported processor types, arithmetic p-field aliases and legacy named chain forms. Test duplicates, rejected conflicts and ordered canonical saves.
- [ ] 1.2 Load PolyObject attributes at the shared object boundary. Compare canonical children, alternate times, standalone resources, generated notes and rollback.

- [ ] 1.3 Check SL-H05 direct units across standalone and embedded loaders with both valid and conflicting representations. Trace a nested missing Track Instance to its physical reference.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results and note any unrun platform checks.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of loss, references, atomicity, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready restore-processor-and-polyobject-aliases` before archive.
