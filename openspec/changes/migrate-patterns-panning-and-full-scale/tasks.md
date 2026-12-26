## Implementation

- [ ] 1.1 Exercise historical and release boundaries for direct Pattern rows, both with and without an empty destination. Reject duplicate containers and conflicting sequences.
- [ ] 1.2 Migrate Score panning and verify equivalent values, omissions, current precedence and invalid inputs.
- [ ] 1.3 Check comments, extended strings, ambiguous assignments and active full-scale transfer with native and both WASM loaders.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results and note any unrun platform checks.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of loss, references, atomicity, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready migrate-patterns-panning-and-full-scale` before archive.
