# Project markers and snap controls

## Why

Composers need to mark the score, navigate cues and choose the grid used for time edits. Existing transport can navigate markers but cannot edit them.

## What Changes

Edit marker position, name and membership, marker row visibility and snap settings. Use the desktop project history and expose validated edits in native Rust and WASM.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers project markers and snap controls.

## Impact

Blue-owned GPL-3.0-or-later work using the current Electron reference and existing dependencies. Keep the MIT data notice, XML compatibility, engine isolation, Java opt-in and release defaults.
