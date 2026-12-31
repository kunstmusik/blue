## Why

A stereo low-pass written directly in an effect should not require a private opcode or restart a held Score. The two channels can have different cutoffs and each must keep its own memory across a move.

## What Changes

Qualify two explicit butterlp calls in the ordered stereo rack. Keep the previous mix when the running engine lacks live preparation or the definition cannot be proved safe. Verify the transition and both channels across history operations.

## Capabilities

### Modified Capabilities

- `csd-generation` — Preserve independent stereo filter state across ordered moves.

## Impact

Portable live compilation, existing engine delivery and desktop reconciliation. No new settings, dependencies, project format or native protocol.
