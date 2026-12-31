## Implementation

- [x] 1.1 Reproduce both failures at the old revision. Adjust widget readers, writers and internal editor copies. Verify precise alpha bytes, lossless fonts and strict diagnostic handling.
- [x] 1.2 Test strict neighboring grammars, both save directions, history and detached resources. Verify issue 770 by digest on native Rust and both WASM targets without project execution.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, pnpm test, pnpm lint, pnpm spec:check and git diff --check.
- [x] 2.2 Licensing — Check provenance, unchanged distributions and notices.
- [x] 2.3 Review — Obtain independent adversarial review of data loss, conflicts, history, coverage, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and the migration disposition. Run `pnpm spec:ready preserve-bsb-project-exchange` before archive.
