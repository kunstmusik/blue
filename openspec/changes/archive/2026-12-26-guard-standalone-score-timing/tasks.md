## Implementation

- [x] 1.1 Reference owner — Reproduce bar two in 3/4 and 7/8 with Electron Score Export, validate through packages/blue-app/src/shared/score-object-file.ts and compare import into the original and a 4/4 project. Record Java authored-field behavior and capture conditions in design.md.
- [x] 1.2 Model owner — Add a file-specific check to rust/crates/blue-data/src/project/score/library.rs and timing_geometry.rs. Verify root, nested, invalid, repeat, duration, unchanged authored timing and project history in tests/project_library_editing.rs.
- [x] 1.3 Desktop owner — Guard the existing workbench/timeline/structure/transforms.rs action before the picker. Exercise rejection without file publication, successful save, cancellation, stale frame and file conflict in transforms/tests.rs. Keep project-local transfers independent.

## Delivery

- [x] 2.1 Checks — Run pnpm rust:test --test all project_library_editing::, pnpm rust:ui:test export_, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original code, stable manifests, unchanged runtime, notices and packaging.
- [x] 2.3 Review — Obtain independent adversarial review of timing assumptions, retained descendants, typed failures, permission and destination ownership. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md` and update openspec/electron-parity.md and openspec/roadmap.md. Run `pnpm spec:ready guard-standalone-score-timing` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of Score menus and warning or picker paths at normal and constrained sizes. Record platform gaps.
