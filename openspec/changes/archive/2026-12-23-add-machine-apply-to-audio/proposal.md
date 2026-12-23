## Why

Electron's Machine editor has an Apply to Audio button that puts changed instrument code, controls and UDOs into the running Project Audio session. GPUI has no such button, so a code change to a Machine is heard only after stopping and starting playback.

## What Changes

- Add Apply to Audio to the Machine editor for Audio and Both Machines.
- Replace the Machine's instrument in the running pass. New notes use the new code. Sounding notes finish with the old code.
- Show pending, applying, applied and failed states with Electron's texts where they fit.
- Keep the old instrument and continue playback when the new one is rejected.

Apply works on the ordinary playback pass, because GPUI plays Machines there. Electron applies only to Project Audio.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: Replacing one private instrument in a running pass.
- `desktop-workbench`: The Apply to Audio control and its states.

## Impact

- `rust/crates/blue-data/src/project/{engine_plan,csd,score}`, `rust/crates/blue-host/src/engine`, `apps/blue-gpui/src/{engine,workbench/sound_object_editor/machine}` and tests
- No C++, XML or dependency change.
