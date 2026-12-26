## Why

The release audit reproduced a silent change of target. Both Rust and TypeScript allow an otherwise unresolved reference to bind to an anonymous object just because its new ID happens to match the reference.

## What Changes

Resolve library references against source IDs and unambiguous historical ordinals. Verify that rejected loads leave the active document intact. Probe combined project upgrade boundaries in both element orders.

## Capabilities

### Modified Capabilities

- `project-xml` — Historical library reference integrity.

## Impact

Phase 210f changes the portable XML load decision on historically ambiguous projects. No changes to explicit project edits, history, preferences, authorization, packaging or the current writer format.
