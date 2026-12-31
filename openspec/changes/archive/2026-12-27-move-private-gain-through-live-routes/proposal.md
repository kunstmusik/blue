## Why

A composer bringing an effect with a private gain opcode into an empty Mixer should be able to move it and edit the coefficient while a source is sounding. The earlier private-gain path requires a Master Post effect already present at Play.

## What Changes

- Reuse the isolated gain recognizer for a newly installed stereo effect.
- Keep the opcode identity across moves. Allow a qualified body change at an unchanged site.
- Use paced stereo captures to verify the source and Send paths, history and refusal.

## Capabilities

### Modified Capabilities

- `csd-generation` — Keep private gain identity on newly placed effects.
- `host-execution` — Confirm qualified in-place changes and ordered moves.

- `desktop-workbench` — Classify confirmed private opcode edits and history on other eligible taps.

## Impact

Existing portable Mixer qualification, host publication and disabled-by-default hardware-free audio checks. No user-authored code is added to the engine protocol.
