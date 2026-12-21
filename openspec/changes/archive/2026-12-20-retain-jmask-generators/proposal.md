## Why

The portable reader only understands Constant and Random with default modifiers.

## What Changes

- Load and save the authored generator, mask, quantizer and accumulator settings as typed values.
- Check canonical reload and malformed input for projects and standalone objects without retaining opaque XML.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-xml` — Structured JMask parameters.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
