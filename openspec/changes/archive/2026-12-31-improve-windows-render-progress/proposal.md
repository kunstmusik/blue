## Why

On Windows an offline render can deliver its early and final progress in the same pipe read. The desktop then has no observed interval in which to respond to Cancel during synthesis.

## What Changes

Give offline stdout a shorter wait on an empty Windows pipe. Keep cancellation, destination protection and reader shutdown independent of progress frequency. Preserve the existing five opt-in timing tests, including their failure criteria.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Windows offline progress and reader shutdown.

## Impact

Original Rust in the GPUI process adapter. No changes to playback, project data, command options, release identity, dependencies or licensing. A short render can still finish before a click.
