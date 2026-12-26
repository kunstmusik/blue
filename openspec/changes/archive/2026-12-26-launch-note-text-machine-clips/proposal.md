## Why

Clips share the Blue Live dependency guard in score/render/live.rs. It refuses every Machine before the existing numeric Score generator can prepare notes.

## What Changes

Launch a direct Score-only Machine using literal Csound note text. Refresh a playing loop at its next repeat using the existing clip revision protocol.

## Capabilities

### Modified Capabilities

- `csd-generation` — Literal Score Machine clips.
- `desktop-workbench` — Refresh literal Machine clips on repeat.

## Impact

Phase 208a affects Score Machine clips. Keep existing project formats, permissions and dependencies. Keep private Machine voices, script-backed refresh and new bin editors separate. Preserve the existing open matched capture task.
