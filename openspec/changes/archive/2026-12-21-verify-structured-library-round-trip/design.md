## Context

See `proposal.md` — Why. Phase 160 (`openspec/changes/archive/2026-12-21-verify-library-instrument-render/`) verified a single `GenericInstrument` transferred through Libraries and Orchestra menus into a project, undone/redone, saved, reopened from Welcome, and rendered via Blue Engine / Csound 7. Structured `BlueSynthBuilder` instruments additionally carry nested `BSBGroup`s, parameter bindings, nested presets referencing dropdown item IDs, and embedded UDOs that must remain independent across same-name copies and round-trip through both Rust and Electron (`@blue/data`).

## Goals / Non-Goals

- Verify a controlled `BlueSynthBuilder` library item with nested `BSBGroup`s, `BSBKnob`s, a `BSBDropdown`, nested presets (`id:` dropdown link), and an embedded UDO across portable `blue-data` tests, standalone resource parity (`rust/parity/resources.mjs`), SQLite + live TypeScript `@blue/data` interoperability (`rust/libraries/storage.test.mjs`), ordinary GPUI interrupted-transfer tests, and an opt-in GPUI + SQLite + Blue Engine offline WAV render test.
- Preserve existing architectural boundaries, `library_transfer`, `blue-data` host neutrality, Phase 104.5 Node.js dependency policy, and Phase 160 passing untouched.
- Non-goals: No UI layout changes, no new production features unless a verified defect requires a separate fix slice, no device audio, no physical Electron GUI launch, and no drag-and-drop transfer claims.

## UI scope

No visible change. Exercise existing Libraries, Orchestra, BSB Presets, and Instrument UDO controls without changing presentation.

## Decisions

1. **Controlled BSB fixture distinguishing every binding in PCM.**
   - Original Assignment 1 (`GenericInstrument`) is configured to fixed `220 Hz` (no score events) so routing leaks cannot satisfy either transferred copy.
   - `LIBRARY_LABEL = "Structured BSB Study"`, instrument name `"Nested Synth"`.
   - Outer `BSBGroup` (`lib-outer-group`) -> inner `BSBGroup` (`lib-inner-group`) containing `BSBKnob` `freq` (`200..1000`, default `440`, `automationAllowed=true`), `BSBDropdown` `mult` (`opt-unison`=`"1"`, `opt-fifth`=`"1.5"`, default index `0`), and `BSBKnob` `amp` (`0..0.5`, default `0.12`, `automationAllowed=true`), backed by `parameterList` (`lib-param-freq`, `lib-param-amp`).
   - Nested preset folder `Tones` with `Base` (`preset-base`: `freq=440`, `mult=id:opt-unison`, `amp=0.12`) and `High` (`preset-high`: `freq=300`, `mult=id:opt-fifth`, `amp=0.16`).
   - Embedded UDO `VoiceTone` (`inTypes="kik"`) returning `poscil kAmp, kFreq * iMult`.
   - Editing Copy 1 via nested preset `"High"` and modifying Copy 1's `VoiceTone` to multiply frequency by `2` yields **900 Hz** (`360 ± 1` upward crossings in 0.4 s at higher peak `0.16`), while untouched Copy 2 yields **440 Hz** (`176 ± 1` upward crossings in 0.4 s at lower peak `0.12`).
   - Note intentional difference from Electron: Rust `rekey_instrument_copy` preserves per-instrument dropdown item IDs and preset IDs inside each independent copy (avoiding broken internal `id:` links), whereas Electron's `BlueSynthBuilder` constructor rekeys dropdown item and preset IDs with a translation map on duplication.
2. **State owners and failure/recovery checks.**
   - `library_transfer` owns the in-flight reservation and detached resource clipboard; `Libraries` owns browsing and preview state; `ProjectHistory` owns durable project edits.
   - Ordinary non-ignored GPUI coverage verifies reserved transfer disables `orchestra-paste` (no fallback to prior local clipboard), worker failure / store reset / retirement leaves project clean with no stale XML leak, stale context menus are ignored safely, and subsequent valid copy recovers.
3. **Cross-app reopen without desktop Node dependencies.**
   - The GPUI binary never spawns Node for cross-app checking; cross-app Electron `@blue/data` reopen and SQLite interoperability live in `rust/libraries/storage.test.mjs`, and standalone resource XML round-trip parity across native Rust, Node WASM, and Chromium WASM lives in `rust/parity/resources.mjs`.
4. **Opt-in isolation.**
   - Keep engine + SQLite helper test `#[ignore]` and using disposable profiles, disposable project files, offline WAV output, and `--test-threads=1`.

## Risks / Trade-offs

- **Copy/paste and preset recall false positives:** Mitigated by requiring distinct frequencies (900 Hz vs 440 Hz vs 220 Hz), relative peak comparison (`0.16` vs `0.12`), silence windows, and checking both persistent IDs and fresh document-local runtime keys across reload.
- **Unexercised paths:** Drag-and-drop transfer, automated BSB parameter lanes, device audio playback, and interactive Electron GUI launching remain outside this verification slice and will be recorded explicitly in capability evidence.

## Constitution and license review

Original test code within existing repository scopes (`GPL-3.0-or-later` for `apps/blue-gpui/`, `rust/parity/`, `rust/libraries/`; `MIT` for `rust/crates/blue-data/`). No new runtime, build, or packaging dependencies. No Node.js helper responsibilities or bundled assets added. Preserves Principle I (portable `blue-data`), Principle II (canonical `.blue` XML and explicit parity notes), Principle III (`ProjectHistory` and clean savepoints), Principle IV (isolated offline engine test), Principle V (regression and PCM evidence), and Principle VI (provenance).
