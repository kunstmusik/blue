## Why

A composer moving a ringing delay above a gain expects its echoes to keep sounding. Blue can already reorder qualified stateless Master Post effects. That does not show whether a processor's memory survives a move. This first phase of the [runtime Mixer plan](../../roadmap.md#dynamic-mixer-gesture-parity) tests that distinction with the existing controls.

## What Changes

- Qualify a stereo, stateful effect already in Master Post at startup and move it across a second, noncommuting processor during ordinary Score playback.
- Preserve the exact running instance and signal history through the move, Undo and Redo. Compare timed audio, session identity, history and independently saved output.
- Keep ordinary project generation and unsupported startup behavior intact. Track all other gestures in the [gesture inventory](../../specs/desktop-workbench/live-mixer-gestures.md).

## Capabilities

### Modified Capabilities

- `csd-generation` — Associate a validated startup processor with a stable live Mixer entry independently of its ordinal.
- `desktop-workbench` — Preserve live processing history through the existing move commands and project history.

## Impact

The planned work touches Blue's portable compiler, existing native session client and desktop Mixer. The first case requires no new controls, runtime services, execution permissions, project fields or file formats. Cross-strip drag, new live insertions and routing are separate phases.
