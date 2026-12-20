# Phase 62 tasks

## 1. Send authoring and transfer

- [x] 1.1 Add the typed send commands and projection in `project/mixer/editing.rs` using the Phase 61 validator. In `tests/mixer_inserts.rs` cover both taps, 0, 1, precise amounts, bad destinations, nonfinite values, hidden cycles and competing automation.
- [x] 1.2 Extend project clipboard support to sends. Check destination rename, delete/recreate, cross-project rejection, amount and curve retention, manual mode on copies, new parameter IDs, and preservation of the original automation and IDs on move. Use authored 0.27, fixed 0.51 and curve-at-zero 0.83 to verify manual copy at 0.27, unchanged original, undo, redo and reload.
- [x] 1.3 Extend `rust/parity/mixer52.mjs` with mixed-chain send cases and compare XML, automation settings, CSD and gate identities. Render a known signal with attenuated direct output and a soloed return to distinguish pre and post placement before and after reload.
- [x] 1.4 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

## 2. Chooser and amount gestures

- [x] 2.1 In `apps/blue-gpui/src/workbench/mixer/`, implement chooser-before-add, a send row, double-click or keyboard editor, destination choices, disabled reasons, busy and orphan states. Test cancellation on prompt, stale frame and destination changes.
- [x] 2.2 Verify pointer and repeated-key amount edits in `workbench/mixer_test/` including one commit on release, cancellation during capture, Escape, blur, zoom, docking, unrelated revision, editor close and Save As. Check fresh stamps after the editor’s own commits.
- [x] 2.3 Test cross-strip Move Send by menu and Alt+M, including stale owner, replaced destination, cycle and Master rejection and exact gate restoration. Check failed ambiguous Copy, Duplicate, Copy, Paste, disabled Cut and Master eligibility through context and keyboard actions. Record the behavior and manual versus automated amounts in the desktop guide.
- [x] 2.4 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [x] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [x] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`. Update the roadmap after verification.
- [x] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.
