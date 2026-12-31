## Implementation

Refresh openspec/specs/rust-development/bundled-project-compatibility.md from rust/parity/corpus.mjs and generation.mjs.

- [x] 1.1 After portable verification run `node rust/parity/corpus.mjs --chromium --compatibility-out /absolute/new-report.json` with a fresh disposable destination and no execution flags. Compare original and canonical XML in live TypeScript, native Rust and both WASM hosts.
- [x] 1.2 Run `node rust/parity/generation.mjs`. Reconcile all 134 paths and 77 originals against 27 both-profile successes and 50 first diagnostics. Investigate drift without regenerating expectations. Test swapped outcomes, changed digest and missing aliases on synthetic reports.
- [x] 1.3 For each blocker identify the next authorized check. Reconcile three historical Java results, 38 unrun candidates and nine deferred External cases. Separate desktop compile, play and offline status.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready refresh-bundled-project-evidence` before archive.
