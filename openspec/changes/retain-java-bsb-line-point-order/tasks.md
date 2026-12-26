## Implementation

- [ ] 1.1 Verify the Java order and TypeScript conflict with a synthetic case. Limit acceptance to typed widget points with an actionable warning.
- [ ] 1.2 Check native and WASM stable saves of the original and synthetic input. Test standalone resources, diagnostics, signed substitution and atomic failure without executing project code.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results and note any unrun platform checks.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of loss, references, atomicity, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready retain-java-bsb-line-point-order` before archive.
