## Why

A composer can drag a user library item before its saved contents arrive. A silent refusal looks like a broken destination. A delayed read must never turn that refused gesture into an insertion or overwrite a more recent Copy.

## What Changes

- Show whether a drag carries the named item or needs a retry, Copy or a saved draft.
- Let Copy fetch the selected saved item independently of pointer movement. Show progress and allow cancellation.
- Reject obsolete reads and transfers when the source changes, disappears or becomes unsafe. Preserve completed independent copies.

Phase 254e covers user library item sources and existing destinations. Folder moves, new destinations, operating system clipboard exchange, cross-application dragging, Preview and Test remain outside this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` covers drag readiness, feedback, Copy and source invalidation.

## Impact

GPUI Libraries and shared transfer handling change. Existing native SQLite reads, compatible destinations, draft ownership and project history remain in place. No portable model, XML, database, permissions, engine or packaging change.
