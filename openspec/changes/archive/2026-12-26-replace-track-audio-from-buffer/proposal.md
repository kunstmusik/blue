## Why

A copied Track AudioClip can be pasted at the cursor, but cannot replace an existing clip without manual removal and retiming.

## What Changes

- Replace one or more Track AudioClips from one same-document audio copy in a single history action. Preserve each target slot and authored start.
- Reject incompatible selections, ambiguous buffers and invalid source or destination bounds before publication.

## Capabilities

### Modified Capabilities

- `project-editing` — Reversible replacement of Track AudioClips.
- `desktop-workbench` — Enable existing buffer replacement for a compatible Track clip selection.

## Impact

Adds a named SelectionEdit variant and JS declaration. Affects portable edit history and GPUI menu dispatch. Existing XML, host permissions, paste and SoundObject replacement stay compatible.
