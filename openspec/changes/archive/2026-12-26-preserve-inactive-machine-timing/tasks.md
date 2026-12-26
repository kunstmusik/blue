## Implementation

- [x] 1.1 Verify the Electron Machine, historical Sound and Java loader rules against the current shared Score XML reader. Add direct Machine and converted Sound cases to rust/parity.
- [x] 1.2 Update placement.rs and Machine configuration replay. Test atomic failure, inactive generation, activation with retained repeat point, stable keys, undo, redo and ordinary timing in machines10.rs. Verify resource and project boundaries.

- [x] 1.3 Check repeated Audio Machine occurrences in score/render.rs and live_machine_plan.rs. Compare controls, clipping guards and CSD, including a single-trigger direct TypeScript comparison.

## Delivery

- [x] 2.1 Checks — Run focused native and differential tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify scope, sources, unchanged dependencies and notices.
- [x] 2.3 Review — Obtain independent adversarial review of owner checks, activation, replay, data loss, new Node requirements and expanded helper responsibilities. Resolve findings and rerun relevant checks.
- [x] 2.4 Evidence — Record comparisons and limitations in `openspec/specs/project-xml/evidence.md`, update the migration inventory, and run `pnpm spec:ready preserve-inactive-machine-timing` before archive.
