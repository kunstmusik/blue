## Why

One mapping for a whole Standard MIDI File loses independent channel choices.

## What Changes

- Prepare a bounded import preview and build a new project from the same notes, selected streams, per-stream instrument IDs, note templates, trim settings and layer grouping.
- Test tempo, note order, template substitution and validation against Electron and keep file access in the native host.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — MIDI stream mapping and grouping.

## Impact

The host owns the immutable parsed preview. Do not re-read an edited file on confirmation or execute imported code. Preserve PPQ, supported formats and existing quotas.
