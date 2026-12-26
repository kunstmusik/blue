## Implementation

- [ ] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx and capture the reference states in design.md before implementation.
- [ ] 1.2 Extend rust/crates/blue-data/tests/layers.rs and rust/parity/layers21.mjs using muted Frozen rows with distinct wrapper and original colors for host-free XML and color parity. Include an already equal wrapper. Test final-Instance refusal separately as a Rust and WASM negative case because TypeScript accepts it.
- [ ] 1.3 Permit direct Frozen wrappers in layers.rs color preflight and inverse replay while retaining all other eligibility rules.
- [ ] 1.4 Exercise timeline/tests/header_context.rs with two selected layers. Check the wrapper after undo, redo, reopen and Unfreeze, stable keys and original color. Use a disposable freeze for sounding generation and compare the file bytes.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify` with native, Node WASM and Chromium against live TypeScript, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [ ] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [ ] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [ ] 2.4 Evidence — Update `openspec/specs/project-editing/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.
