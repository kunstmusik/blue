# Phase 60 tasks

## 1. Effect creation and cloning

- [x] 1.1 Extend `project/mixer/editing.rs`, `effect_editing.rs` and the identity index. In native effect tests create on both taps and Master, duplicate and repeatedly paste a nested effect with opcodes, parameters and a curve. Check fresh IDs, exact inverse positions, preserved replacements and unrelated assignments.
- [x] 1.2 Test repeated undo and redo across save with enabled unassigned curves, private inverse rejection and depth boundaries for Master to grouped Track paste, including successful reload just inside the limit. Check forged transfer data, bad widget or opcode links, ID collisions, malformed ports, empty destinations, stale selection and cut of a referenced effect. Assert atomic failure, preserved clipboard and unchanged redo.
- [x] 1.3 Verify `rust/js/effect.test.mjs` and `rust/parity/mixer52.mjs` against detached TypeScript effect copies, XML, private UDO handling and CSD. Independently change each copy and check offline output.
- [x] 1.4 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

## 2. New Effect and project clipboard

- [x] 2.1 Reuse `apps/blue-gpui/src/workbench/effects/definition.rs` and `mixer/inserts.rs`. Open on empty Bus Pre, verify Modern stereo defaults and designer, then Cancel, reject and OK. Assert that only OK appends and opens no phantom window.
- [x] 2.2 Own one buffer per project in the existing session/workbench boundary. Test different taps and frames, repeated paste after selection, empty-chain append, source mutation, two projects and editor closure. Check menu and keyboard availability, including text input focus.
- [x] 2.3 Test cut with two dirty drafts, failed removal and success. Undo across a savepoint and verify original keys, selection, window retirement and no accidental rebinding. Document the private clipboard boundary in the app guide.
- [x] 2.4 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [x] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [x] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`. Update the roadmap after verification.
- [x] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.
