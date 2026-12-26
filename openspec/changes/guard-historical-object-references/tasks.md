## Implementation

- [ ] 1.1 Resolve source references before assigning permanent IDs. Verify mixed identities, missing IDs, nulls, source paths, rollback and stable canonical reload.
- [ ] 1.2 Compare the Java registration rule and live TypeScript loader with native Rust, Node WASM and Chromium WASM, including nested and launcher references.
- [ ] 1.3 Verify combined versioned upgrades and root element order, including previews and invalid values.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results and note any unrun platform checks.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of loss, references, atomicity, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready guard-historical-object-references` before archive.
