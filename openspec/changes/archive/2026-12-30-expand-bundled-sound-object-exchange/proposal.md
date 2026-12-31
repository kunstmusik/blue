# Exchange the reviewed SoundObject examples

## Why

Composers can already reopen and perform the bundled LineObject and PianoRoll examples in Rust. The marker trials leave open whether edits that change their sound survive an exchange with Electron.

## What Changes

- Compare two successive instrument edits on disposable copies of lineObject2.blue and pianoRoll.blue.
- Verify canonical saves, reversal, reload, both CSD profiles and optional measured stereo output. Retain the separate source and execution gates.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` extends the reviewed example exchange and offline audio requirements.

## Impact

Only development comparisons change. There is no new project permission, application API, dependency, shipped example or distribution change.
