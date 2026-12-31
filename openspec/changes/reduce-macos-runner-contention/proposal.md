## Why

Ten of 48 macOS jobs across twelve desktop pushes failed to acquire a runner. A separate MIDI check competes for the same Apple silicon machines, and manual recovery makes delays hard to compare.

## What Changes

- Run the macOS host MIDI checks in the desktop verification job. Keep Linux and Windows independent.
- Measure queue time, cancelled jobs and runner time by attempt. Retry confirmed acquisition failures with a bounded delay and a two-retry ceiling.
- Preserve the installer cadence, native audio checks, release permissions and Apple silicon targets.

## Capabilities

### Modified Capabilities

- `rust-development` — desktop CI availability and recovery.

## Impact

Desktop workflows, validation scripts and maintainer diagnostics. GitHub activates completion listeners on the default branch.
