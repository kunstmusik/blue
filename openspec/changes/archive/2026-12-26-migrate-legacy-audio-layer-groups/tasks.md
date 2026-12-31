## Implementation

- [x] 1.1 Migrate historical group, container and layer names before hydration. Preserve Track content and mixer associations.
- [x] 1.2 Exercise mixed forms, canonical collisions, missing IDs, malformed content and atomic failure with synthetic cases and both live reference fixtures.
- [x] 1.3 Check the first remaining diagnostic on the digest-pinned original without executing it.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate native, Node WASM and Chromium results and note any unrun platform checks.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of loss, references, atomicity, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready migrate-legacy-audio-layer-groups` before archive.
