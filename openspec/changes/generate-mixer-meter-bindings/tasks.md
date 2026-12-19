# Phase 63 tasks

## 1. Portable generation and bindings

- [ ] 1.1 Extend `rust/crates/blue-data/src/project/csd.rs` and `csd/playback.rs` with an explicit meter option and typed result for playback, Live and a standalone host-backed project snapshot. Compare standalone metered realtime with `buildStandardCSD` and check the default paths are unchanged, each host request occurs once and disk always suppresses taps.
- [ ] 1.2 Implement the reference windows, per-output taps and map in `csd/orchestra/routing.rs` and the processing owner. Test source, submix, Master, reordered dependencies, duplicate names, output gates, silent direct paths, alias handling, zero-based lane keys and output counts. Reproduce a 42-byte UTF-8 prefix collision with reversed return processing and distinct signals. Assert key ownership jointly across declarations, taps and map. Record the TypeScript discrepancy without relaxing unrelated comparisons.
- [ ] 1.3 Expose validated options and results in `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/`. Check runtime shape and TypeScript declarations under Node and Chromium, rejection of malformed options, and unchanged unmetered signatures. Document request, units and output shape in `rust/js/README.md`.

## 2. Differential checks

- [ ] 2.1 Extend `rust/parity/playback4.mjs` and `project-suite.mjs` with explicit metered and unmetered TypeScript calls. Compare full CSD and portable map fields for Playback and Live. Verify standalone score, tempo, effects and rendered audio are unchanged apart from instrumentation.
- [ ] 2.2 Use `tests/playback4.rs` and disposable known-signal examples for mono, stereo, multichannel, muted source and active send. Assert each tap is owned by the expected strip. Keep all ordinary per-project generation pins intact.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [ ] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [ ] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [ ] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/csd-generation/evidence.md`. Update the roadmap after verification.
