## Why

Adding a new Subchannel and a parallel Send should leave the saved Send and its delay sounding at the confirmed level.

## What Changes

- Support an additional empty Subchannel and its manual source Send while retaining the original saved processor.
- Keep both Send controls distinct through changes, removal, Undo, refusal and recovery.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Parallel Sends beside a saved Subchannel delay

## Impact

Bounded shared routing from a saved manual Subchannel delay. Preserve terminal Master, source ownership and the original delay. Defer automation and multiple concurrent processor replacements.
