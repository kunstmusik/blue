## Why

Composers can play a project but cannot audition a passage or see which beat Csound is performing. The desktop also counts compilation and device startup as playback time.

## What Changes

- Add project marker navigation, rewind, play, stop, follow and loop controls with position and selection readouts.
- Make the root score time bar select a render start or a range. Store committed changes in project history.
- Opt the GPUI one-shot player into elapsed audio time from Blue Engine. Preserve the existing default CLI, file format, raw CSD workflow and execution safeguards.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds reversible transport changes in Rust and WebAssembly with a root time bar gesture.
- `desktop-workbench` adds a playback transport and audio clock for the active project.

## Impact

Touches the portable model and bindings, GPUI and the native engine. Implement within existing license scopes using original code and existing dependencies. No migration, device access on open, script authorization change or release default change. Live seeking, pause, gapless looping and editing marker definitions are outside this increment.
