## 1. Reference and regression

- [x] 1.1 Desktop owner records the running Electron baseline in design.md and reproduces the GPUI unsupported route in workbench/timeline/tests/pattern_grid. Confirm a direct source fixture loads and generates in both implementations.
- [x] 1.2 Portable owner supplies a Blue-owned fixture under rust/fixtures with same-name rows, distinct rolls and repeated triggers. Assert current placed-only exclusion, source ownership failure cases and expected generated events.

## 2. Portable editing

- [x] 2.1 Portable owner shares validated roll logic in score/nodes.rs, score/piano/editing.rs and clipboard helpers. Add the typed operation and private inverse in operation.rs, preserving existing APIs and history accounting.
- [x] 2.2 Test move, resize, insert/remove, clipboard, settings, custom fields, duplicate notes, reordered rows, cross-owner rejection, undo/redo keys, no-op, redo branching, canonical reload and both CSD profiles. Register new integration modules in tests/all.rs.
- [x] 2.3 Bindings owner extends blue-data-wasm/src/project.rs, rust/js wrappers, declarations, docs and tests. Check strict invalid inputs, unchanged placed routes and live TypeScript comparisons in rust/parity across native, Node WASM and Chromium.

## 3. Desktop integration

- [x] 3.1 GPUI owner connects timeline/section.rs, structure/headers.rs, project/inspection.rs and project/draft.rs to the source-bound roll. Check reveal, focus, navigation restoration, invalidation, disabled audition and preserved GenericScore, PatternObject and PolyObject behavior.
- [x] 3.2 GPUI owner routes gestures, settings, clipboard, delayed actions, draft settlement and history through workbench/score_panel.rs and the existing editor. Verify active and empty cells, stale commands, detached frames, IME, Escape, removed or moved rows and repeated selection.
- [x] 3.3 Exercise commit, undo, redo, save, edit, undo to clean, failed save, close/reopen, generation, healthy playback reconciliation and cancelled previews. Verify no outer trigger changes and no extra project history on focus or selection.

## Delivery

- [x] 4.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect untracked files.
- [x] 4.2 Licensing — Recheck fixture provenance, headers, manifests, licenses and unchanged notices.
- [x] 4.3 Review — Obtain independent adversarial review of owner identity, callbacks, history, rendering, API compatibility and absence of new Node requirements or expanded helper responsibilities. Resolve findings and rerun checks.
- [x] 4.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md with actual results and limitations.
- [x] 4.5 Visual — Compare matched Electron and GPUI captures for both entry points, docked and floating focus, normal and constrained layouts and zoom extremes. Record platform gaps and intentional differences.
