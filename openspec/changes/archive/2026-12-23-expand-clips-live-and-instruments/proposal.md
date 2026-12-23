## Why

Clips playback in GPUI accepts one fixed synth graph with unprocessed GenericScore or PianoRoll clips. Any other instrument, mixer or note processor is refused, and turning a control waits for the next Play. Electron launches clips from most projects and keeps controls live.

## What Changes

- Deliver BSB, BlueX7 and mixer control edits to a running Clips or combined Score and Clips session.
- Accept several instruments, BlueX7, UDOs, function tables and tempo in the Clips graph.
- Accept mixers with effects, Sends and buses.
- Accept clips from every sound object that produces numeric notes without a script, with their note processors.
- Accept script clips when that runtime was already allowed for the project.

Audio clips, automation that belongs to clips, and Machine clips are left for a later change.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `csd-generation`: Which graphs and clip contents compile for launch.
- `desktop-workbench`: Live controls while Clips play.

## Impact

- `rust/crates/blue-data/src/project/{clips,engine_plan,csd/playback,score/render/launcher}`, `rust/crates/blue-host/src/engine`, `apps/blue-gpui/src/engine/{live,server/launcher}` and tests
- No C++, XML or dependency change and no new permission.
