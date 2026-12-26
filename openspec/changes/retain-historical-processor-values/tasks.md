## Implementation

- [ ] 1.1 Load and round-trip literal Equals values and signed SubList starts. Reject invalid new edits and invalid end bounds.
- [ ] 1.2 Test existing project history, current and neighboring edits, preset transfers, numeric generation and literal generation refusal. Exercise the desktop fields and native and WASM resource and project boundaries.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results and note any unrun platform checks.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of loss, references, atomicity, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready retain-historical-processor-values` before archive.
