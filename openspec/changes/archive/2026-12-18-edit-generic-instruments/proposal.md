## Why

Phase 13 should make it possible to change what a score sounds like without leaving the Rust app. The workbench can edit a GenericScore but exposes instrument bodies only in generated CSD.

## What Changes

- Show the arrangement in an Orchestra tab and edit the Csound body of an assigned GenericInstrument. Identify other instrument classes without offering a generic text replacement.
- Add detached instrument targets and a validated, reversible body edit on native Rust and WASM. Preserve the original class, assignment, globals, opcodes and metadata.
- Use the same pending draft, selection checks, undo history, savepoint and playback invalidation as score changes.

## Capabilities

### Modified Capabilities

- `project-editing` gains assignment selection, Csound body editing and combined project patches.

## Impact

Rust blue-data, WASM and its JS consumer, differential fixtures and the GPUI workbench change together. Existing .blue readers and writers stay in use. This is original GPL-3.0-or-later work in the existing license scope, retaining the Blue data MIT notice. No new dependencies or execution paths.
