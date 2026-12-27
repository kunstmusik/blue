## Why

An invalid later step of an internal channel plan could leave an earlier change visible after rejection. No ordinary project gesture is known to create the invalid plan today.

## What Changes

- Publish the complete owner and ordered channel changes together, including history replay.
- Resolve both linked group names before replacing either and restore the individual original names.
- Inject internal failures in addition to testing public commands.

## Capabilities

### Modified Capabilities

- `project-editing` — Atomic linked Mixer changes across owner edits

## Impact

Portable changes to Arrangement and Score ownership, Mixer channel operations and history. No new edit type or serialization change.
