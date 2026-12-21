## 1. Portable and cross-app verification

- [x] 1.1 Subagent 1 (`rust/crates/blue-data/tests/library_instruments_effects.rs`): Add focused tests pasting two same-name copies of the controlled structured `BlueSynthBuilder` fixture (nested `BSBGroup`s, `BSBKnob`s, `BSBDropdown`, nested presets with `id:` link, embedded UDO `VoiceTone`), proving distinct persistent and document-local identities, independent preset recall and UDO divergence, CSD bindings and UDO declarations, undo/redo, and rejected transfers preserving redo; verify with `pnpm rust:test --test library_instruments_effects`.
- [x] 1.2 Subagent 1 (`rust/parity/resources.mjs`): Add the structured `BlueSynthBuilder` instrument XML to standalone resource parity so native Rust, Node WASM and Chromium WASM cross-read against live TypeScript `@blue/data`.
- [x] 1.3 Subagent 1 (`rust/libraries/storage.test.mjs`): Add a cross-app SQLite and `.blue` reopen test exercising Electron `@blue/data` two-copy paste/edit and reopening a Rust-canonical two-copy project with zero diagnostics and equivalent CSD while keeping the SQLite original unchanged; verify with `node --test rust/libraries/storage.test.mjs`.

## 2. GPUI transfer, recovery and offline PCM verification

- [x] 2.1 Subagent 2 (`apps/blue-gpui/src/workbench/offline/tests/authoring/library_instrument.rs` or `apps/blue-gpui/src/workbench/libraries/tests.rs`): Add ordinary non-ignored GPUI test covering reserved/in-flight transfer disabling `orchestra-paste` without fallback, interrupted copy/store reset/retirement leaving project clean, stale Orchestra context menu rejection, and subsequent recovery; verify with `pnpm rust:ui:test library_interrupted_transfer`.
- [x] 2.2 Subagent 2 (`apps/blue-gpui/src/workbench/offline/tests/authoring/library_instrument.rs`): Keep Phase 160 passing untouched and add opt-in `library_bsb_instrument_copies_presets_udos_reopen_and_render` pasting two same-name copies via Libraries and Orchestra menus, exercising undo/redo and clean savepoints, recalling nested preset `"High"` and editing `VoiceTone` on Copy 1 only, reopening from Welcome with cleared clipboard and verifying fresh runtime keys and matching CSD, and verifying 32 kHz stereo PCM16 WAV (900 Hz higher peak for Copy 1, 440 Hz lower peak for Copy 2, silence windows, unchanged project and SQLite original); verify both opt-in tests with `--test-threads=1`.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:verify`, `node --test rust/libraries/storage.test.mjs`, both opt-in library render tests (`--test-threads=1`), `pnpm rust:ui:verify`, `pnpm test:governance`, `node --test scripts/check-electron-parity.test.mjs`, `node scripts/check-electron-parity.mjs`, `pnpm spec:check` and `git diff --check`.
- [x] 3.2 Licensing — Confirm no new runtime, build, packaging or Node.js dependencies, no expanded helper responsibilities, and existing license scopes/notices remain unchanged.
- [x] 3.3 Review — Complete independent adversarial review of the integrated diff against the spec, Electron reference, failure paths and licenses; resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with Phase 161 results, commands, PCM measurements, review fixes and unexercised paths.
- [x] 3.5 Visual — Confirm no visible change and no screenshots required.

## Workflow follow-up

- Run `pnpm spec:ready verify-structured-library-round-trip`, archive with `pnpm exec openspec archive verify-structured-library-round-trip`, re-run `pnpm spec:check` and commit the reviewed Phase 161 slice.
