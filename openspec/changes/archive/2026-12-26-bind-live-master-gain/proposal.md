## Why

A manual gain knob already works in ordinary Score playback. Its presence on Master Post blocks the negotiated insert rack, so otherwise supported chain and routing edits can require replay.

## What Changes

- Admit one manual gain per eligible startup stereo Master Post insert. Keep literal processors and the existing compiled writer alongside live bypass, reordering and routing.
- Reject attempts to create a writer in a cold processor, lose a bound owner or reuse its channel for an unrelated effect. Preserve stock fallback.

## Capabilities

### New Capabilities

### Modified Capabilities

- `csd-generation` qualifies an existing manual gain writer for the negotiated Master Post processor.
- `host-execution` retains the writer and native processor through live revisions.

## Impact

Portable playback companions, the managed Blue Engine client and ordinary desktop Score tests. No project format, stock renderer, engine protocol or permission changes.
