## Why

The [dynamic Mixer review](../../roadmap.md#dynamic-mixer-gesture-parity) still separates the Phase 263 effect-library drop from the playback check and the Phase 264b automation simulation from measured gain. A working drag or receipt alone cannot establish that the running Score used the new processor or writer.

## What Changes

- Exercise the library drop during the same running Score, including Undo, Redo and a second independent transfer.
- Measure a startup gain through manual preview, assignment, an automation point, return to manual control and history.
- Distinguish these supported Master Post cases from broader effects and additional session profiles.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — acceptance criteria for audible delivery through the existing desktop paths.

## Impact

Desktop tests, controlled fixtures in memory and capability evidence. No new runtime or packaged services.
