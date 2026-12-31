## 1. Confirm baseline

- [x] 1.1 Desktop owner reconciles 253e and 254a/b, captures Electron before implementation in design.md and verifies the GPUI gap. Check keyboard, drag, scroll, disabled and focus behavior.
- [x] 1.2 Model owner extends the Phase 161 nested study in rust/crates/blue-data/tests/library_instruments_effects.rs. Reuse library_instrument_automation.rs for curves, lock and copy checks. Keep the original structured-bsb-two-copy-rust.blue fixture intact.

## 2. Implement and verify

- [x] 2.1 Model owner implements detached projection and typed value preparation in resource/editing.rs. Exercise bounds, resolution, ambiguous and locked bindings, wrong owner, stale generation, no-op, failed batches and canonical reload. Combine metadata and 254a edits. Check untouched fields, IDs, preset links and automation.
- [x] 2.2 Desktop owner reuses bsb/{layout,paint,numeric,gesture}.rs through a detached adapter and library_item/{editor_view,draft}.rs. Test real pointer and keyboard events, nested clipping, zoom, cancellation, reused widget IDs, stale release after remount, local undo/redo and branching alongside text drafts. Assert zero live parameter, project history and SQLite writes during editing.
- [x] 2.3 Publication owner exercises library_item/{publish,conflict,shutdown}.rs and rust/parity/library-interop.mjs with disposable profiles. Cover knob-only and combined saves, parking, Save All, Cancel, Revert, Discard, competing writes, replaced store, reload failure and uncertain acknowledgements. Check Electron read and resave then Rust reopen and unchanged equivalent bytes.
- [x] 2.4 Parity owner extends rust/parity/resources.mjs nestedLibrarySynth coverage. Compare original and edited XML on native Rust, Node WASM, Chromium WASM and live TypeScript. Inspect realtime and disk CSD by assignment and effective VoiceTone call. Verify project transfer undo/redo, clean savepoint, fresh IDs, independent recall of High and Base and save/reopen.
- [x] 2.5 Desktop owner extends library_bsb_instrument_copies_presets_udos_reopen_and_render separately under opt-in silent engine checks. Transfer once at 440 Hz, save Freq at 660 with unchanged VoiceTone and Unison, then transfer again. Measure separate note windows for 440 and 660 Hz, amplitude and intervening silence. Keep conflicting edits and preset recall in separate cases.

## Delivery

- [x] 3.1 Checks — Run focused model and `pnpm rust:ui:test` cases, `pnpm rust:libraries:test`, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect new files. Distinguish silent PCM, simulated input and physical checks.
- [x] 3.2 Licensing — Verify provenance, scope, dependencies, notices and packaging against design.
- [x] 3.3 Review — Independently challenge the integrated workflow, owner authentication, rollback, pending text, project isolation, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md with results, differences and deferred controls.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots at recorded sizes, scale, zoom, theme and states. Record typography, panel geometry, disabled controls, focus, pointer alignment, differences and unverified platforms.
