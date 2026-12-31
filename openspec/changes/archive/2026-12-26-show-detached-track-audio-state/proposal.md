## Why

The detached Track editor can call draft C failed when the engine rejected B. It also reports an edit if the composer types the sounding A back over a committed B. The first case obscures whether a correction has been tried. The second confuses project changes with the sound used by new notes.

## What Changes

- Phase 255b makes the visible GenericInstrument Track body drive the audio status in its detached editor. Show Modified, Applying or Failed for the right source, with a separate busy guard. Identify known ineligible passes as Next Play.
- Preserve existing explicit Apply, IME settlement, retry, diagnostics, close cancellation and confirmed rollback. Keep held notes and performance controls independent of status.
- Cover drafts during preparation and rejection, local undo, Save, project undo and redo, close and replay. Keep the existing host qualification and evidence for audible behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` distinguishes the displayed Track source from the committed document and the request in flight.

## Impact

GPUI scheduled Track status, detached editor and tests. No new owner, audio profile, protocol, authority, history operation, XML, portable API, dependency or release change.
