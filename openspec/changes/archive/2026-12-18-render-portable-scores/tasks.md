## 1. Portable generation

- [x] 1.1 Extend numeric events in score/render with bounded arithmetic, relative starts and explicit carry. Add focused positive and negative tests.
- [x] 1.2 Render tracker grids using tracker.rs and score timing. Compare step counts, templates, ties, column conversion and limits.
- [x] 1.3 Integrate line resources with the timeline, arrangement and CSD writer. Check table reservations, reuse, clipping and unavailable profiles.

## 2. Validation

- [x] 2.1 Add live TypeScript differential checks across native and WASM. Measure the no-host generation inventory without running guest code.
- [x] 2.2 Run pnpm rust:verify, offline audio, pnpm rust:ui:test, workspace and spec checks. Review failures, record reference and licensing evidence, and address adversarial review findings.
