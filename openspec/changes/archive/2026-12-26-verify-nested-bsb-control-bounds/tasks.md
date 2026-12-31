## 1. Baseline

- [x] 1.1 Desktop owner records the running Electron instrument and effect baseline in design.md before changes. Reuse test_support.rs nested_banks and the mixed-control variant. Record configured fields and measured paint separately in performance and design modes.

## 2. Geometry and gestures

- [x] 2.1 Desktop owner extends apps/blue-gpui/src/workbench/bsb/layout/tests.rs for independent sibling extrema, effect fit, current-group coordinates, selector and XY hits, tiny styled labels and dropdown choice stability. Reuse native fallback, knob and bank checks.
- [x] 2.2 Exercise the existing orchestra_test and effect paths. Check navigation, scrolled last-member hits and clipped misses, keyboard focus, zoom during drag, Escape, stale release, recall, undo and redo. Verify unchanged authored geometry and identities. Fix only reproduced discrepancies in the shared layout, paint or input owner and add a focused failing case first.

## Delivery

- [x] 3.1 Checks — Run focused `pnpm rust:ui:test` filters, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files. Separate native font results from headless tests.
- [x] 3.2 Licensing — Verify fixture and font provenance, notices, dependencies and packaging against the design.
- [x] 3.3 Review — Independently challenge the integrated change for actual clipping, stale gestures, incorrect titles or padding, accidental authored-data edits, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Record measurements, source revisions, intentional differences and unresolved checks in `openspec/specs/desktop-workbench/evidence.md`. Update openspec/electron-parity.md and openspec/roadmap.md without implying detached editor coverage.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots in both modes at normal and constrained sizes. Check 50%, 100%, 120%, 200% and 300% zoom, scroll, focus, font fallback, selection and menu states. Separate macOS, Linux and Windows and available display densities. Retain open comparisons.
