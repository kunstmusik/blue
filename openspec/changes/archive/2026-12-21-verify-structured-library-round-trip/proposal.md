## Why

Phase 160 verified transferring a disposable Unified Libraries `GenericInstrument` through project history, save/reopen, CSD and offline audio, but structured `BlueSynthBuilder` instruments with nested groups, presets and embedded UDOs remain unverified end to end across duplicate pastes, interrupted transfers, cross-app reopen and measured PCM.

## What Changes

- Extend portable `blue-data` and standalone resource parity tests with a controlled `BlueSynthBuilder` instrument containing nested `BSBGroup`s, nested presets with a `BSBDropdown` `id:` link and `BSBKnob`s, and an embedded UDO.
- Verify cross-app SQLite and `.blue` project interoperability between Rust and live TypeScript `@blue/data` without mutating the shared library entry.
- Add ordinary GPUI coverage for interrupted/reserved library transfer, stale menus and recovery protecting project state, history and clipboard.
- Add an opt-in GPUI + SQLite + Blue Engine acceptance test pasting two same-name structured BSB copies through Libraries and Orchestra menus, editing only Copy 1's nested preset and embedded UDO, verifying undo/redo and clean savepoints, reopening with fresh document-local runtime keys, and measuring stereo offline WAV PCM that distinguishes Copy 1, Copy 2 and Assignment 1.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Structured BlueSynthBuilder library round trip through cross-app reopen and disk rendering.

## Impact

Test-only verification across `rust/crates/blue-data/tests/`, `rust/parity/`, `rust/libraries/`, and `apps/blue-gpui/src/workbench/offline/tests/authoring/`. No new production dependencies, helper services, packaged assets or UI presentation changes. Keeps Phase 160 passing and uses isolated disposable profiles and projects.
