# Phase 28 tasks

Use the [design](design.md) and both [project](specs/project-editing/spec.md) and [desktop](specs/desktop-workbench/spec.md) scenarios. Run commands from the repository root unless a directory is given. Sections 1–4 form the implementation handoff. The integrating reviewer owns Delivery. Keep one writer per build directory.

## 1. Portable document

- [x] 1.1 In `rust/crates/blue-data/src/project/score/piano/editing.rs` add the typed resize and exact private inverse. In `tests/piano_roll.rs` verify the operation label, revision, change kind, history state, target stability, native replay of both times, nested fields and overrides, note order and unchanged move behavior.
- [x] 1.2 Use `src/project/editing/error.rs` for typed failures. Test wrong and stale targets, invalid indices, nonfinite values, overflow, nonpositive and collapsed spans, signed starts, historical zero, exact repeats and strict named decoding. Save and reload `(-0.25, 1/64)` at 64 pixels per beat to prove the visual minimum stays local to the UI. Prove rejection and no-op preserve document state and revision. Run `pnpm rust:test --test piano_roll`.

## 2. Consumer and differential checks

- [x] 2.1 Extend `rust/js/index.d.ts` and document the operation in `rust/js/README.md`. Exercise the existing raw WASM entry and wrapper in `index.test.mjs` and `types.test.ts`. Check accepted shapes, invalid and mixed fields, private restore rejection, diagnostics, stale revisions and cancellation of pending compilation only on a committed edit.
- [x] 2.2 Extend `rust/parity/piano-roll27.mjs`, `rust/parity/exercise.mjs` and `rust/crates/blue-data/examples/project_xml.rs`. Apply both trims and a repeat to the live TypeScript model. For invalid and stale edits leave the reference unchanged and assert native errors and WASM messages. Compare all snapshots, native inverse replay, diagnostics, canonical reload after each trim and full CSD in both profiles. Pin the two individual event replacements from the design.
- [x] 2.3 Give the separate `(0, 12)` extension case an explicit change expectation. Verify all 11 retimed events against TypeScript, including the sibling in the design. Run `pnpm rust:parity --target all --fixture "placed PianoRoll"` and confirm the new and existing cases ran on native, Node WASM and Chromium WASM.

## 3. Desktop editor

- [x] 3.1 Before editing, inspect the Electron sources and matched captures described in the design. In `apps/blue-gpui/src/workbench/piano_roll/geometry.rs` share hit classification for cursor and press. Cover overlaps, four-pixel notes, strict thresholds, shared row boundaries, real and clipped edges, scrollbars, blank rows, app zoom and body moves in `geometry/tests.rs`.
- [x] 3.2 Test the anchored calculation on both edges. Include off-grid grabs, disabled and fractional snap, half ties, right-edge decimal rounding, minimum duration, both one-pixel precision cases in the design, near-zero ends, signed starts, vertical motion and returning to press x. Check 50%, 100% and 300% app zoom give equivalent beats.
- [x] 3.3 Extend the existing gesture in `workbench/piano_roll.rs` and preview in `piano_roll/drawing.rs`. Verify the cursor, selection, duration and fixed edge during preview. Verify foreground preview over a sibling, frozen extent until commit, no durable work on pointer movement, no duplicate painted note and no new controls. Update the piano roll instructions in `apps/blue-gpui/README.md`.
- [x] 3.4 Recheck the gesture's validity in `workbench/score_panel.rs`. Extend `workbench/timeline/tests/piano_roll.rs` for one labeled history entry per change, a final position different from the last preview, selection, dirty state, save between trims, undo, redo, branching, failed publication and playback invalidation. Use disposable copies and existing session tests where applicable.
- [x] 3.5 Exercise all cancellation transitions from the design, including pending drafts, read-only mode, stale queued edits, loss and recovery of focus, activation or pane visibility before delivery, selection changes away and back, and a tab or viewport change before repaint. Keep the move-request regressions. Run `pnpm rust:ui:test piano_roll` and confirm cancellation, rejection and no-op preserve desktop redo.

## 4. Integrated handoff

- [x] 4.1 Run the checks listed in Delivery against the integrated implementation. Report commands, outcomes, any unrun checks and remaining differences. Inspect the diff and untracked files for accidental output, example changes or refreshed baselines.
- [x] 4.2 Reproduce both trims from the design in GPUI, undo, redo, save and reopen. Supply matched Electron and GPUI screenshot paths outside the repository for hover, preview and release. Record dimensions, zoom and differences, including a constrained dock check.

## Delivery

- [x] 5.1 Checks — Verify `pnpm rust:verify`, `pnpm rust:ui:test`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. In `apps/blue-gpui` verify `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo build --locked`.
- [x] 5.2 Licensing — Run `pnpm rust:licenses portable` and `pnpm rust:licenses gpui`. Confirm provenance, lockfiles and notice obligations against the design.
- [x] 5.3 Review — Independently challenge the integrated behavior, wire rejection, inverse replay, competing commands, stale publication and Electron differences. Resolve findings and rerun affected checks.
- [x] 5.4 Evidence — Record parity, save and history results in `openspec/specs/project-editing/evidence.md` and gesture, visual and review results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 5.5 Visual — Compare matched Electron and GPUI screenshots for layout, theme, styling, note bounds and interaction state at the same width, display scale and zoom. Explain remaining differences.
