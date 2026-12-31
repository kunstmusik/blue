# Move a note in a placed piano roll

## Why

Piano rolls can already load and generate notes. A first reversible edit should preserve the project's own scale and timing, survive a save and match Electron's coordinate system.

## What Changes

- Inspect a placed PianoRoll, including existing notes, tuning, grid and snap. Move one note in time and pitch through a validated document operation with exact history.
- Use the score editor dock for the notes, selection and drag preview. Follow the Electron layout and current project zoom.
- Compare the shipped nonstandard scale example against TypeScript on native Rust and both WASM targets. Keep note creation, deletion, resizing, multi-selection, extra fields, test playback and editing the roll's settings for later.

## Capabilities

### Modified Capabilities

- `project-editing` — Expose a revision-bound projection and reversible note coordinates.
- `desktop-workbench` — Show a scaled piano roll and commit or cancel one drag.

## Impact

Affects the portable Rust model, its JS and WASM adapters, parity tests, the GPUI inspector and score editor. Existing XML, licenses and runtime permissions remain unchanged.
