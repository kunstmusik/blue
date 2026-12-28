## Why

Duplicate and Paste allocate new widget identities. Two effects already stored in a project can have equal names and identical local widget IDs. The compiled control address for one must never change the other.

## What Changes

- Verify independent compiled control ownership after saving and reopening a project containing two such effects.
- Correct any demonstrated mismatch in owner, parameter or channel selection.

## Capabilities

### Modified Capabilities

- `csd-generation` — Preserve per-effect identity in manual control proposals and committed updates.

## Impact

Portable Mixer engine-plan tests and evidence. No intentional serialization or protocol change.
