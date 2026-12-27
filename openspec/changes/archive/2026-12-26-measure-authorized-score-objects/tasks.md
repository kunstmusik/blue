## 1. Measure selected PolyObjects

- [x] 1.1 Reference owner — Inspect the running Electron selection menu, record normal and constrained captures in design.md, and compare controlled objective requests against packages/blue-app/src/main/score-object-test.ts.
- [x] 1.2 Portable owner — In blue-data score/render.rs, score/selection.rs, score/selection/transform.rs and operation.rs, prepare the complete selection on one snapshot through the existing injected host. Keep the wire edit host-free and bind measured values to the originating history identity.
- [x] 1.3 Native test owner — In tests/selection_objective.rs use deterministic replies for nonzero origin, ties, transforms, muted rows, mixed selection, invalid bounds, denial, empty generation, cancellation, stale snapshots, exact authored-unit restoration and callback-free undo and redo. Check canonical save and reload.
- [x] 1.4 Desktop owner — In apps/blue-gpui/src/project.rs and workbench/timeline/structure/transforms.rs use the existing worker, history and permission scopes. Exercise invalid drafts, closed or changed owners, stale grants, competing edits, duplicate actions, pending selection changes, keyboard dispatch and cancellation. Confirm no generated work in menu checks or replay and preserve playback invalidation.
- [x] 1.5 Comparison owner — Compare controlled generated note bounds with Electron and live TypeScript, including a nested processor and a Track control. Record injected request counts, intentional differences and limits separately from runtime evidence.

## Delivery

- [x] 2.1 Checks — Run pnpm rust:test --test all selection_objective:: and focused desktop tests, `pnpm rust:verify`, pnpm rust:ui:test, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect untracked files and preserve WASM host-free rejection.
- [x] 2.2 Licensing — Check imports, dependencies, attribution, package notices and unchanged runtime scope against the design.
- [x] 2.3 Review — Obtain independent adversarial review of snapshot and grant lifetime, side effects, history, cancellation, platform limits, Node and helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results, references and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`. Update openspec/electron-parity.md and openspec/roadmap.md. Run `pnpm spec:ready measure-authorized-score-objects` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures of menus, pending and rejected states at normal and constrained sizes, scale and zoom. Record specific differences and remaining platform checks.
