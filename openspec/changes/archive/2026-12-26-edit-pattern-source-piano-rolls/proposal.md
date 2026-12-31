## Why

A composer can edit a placed PianoRoll, but Edit Sound Object on a Pattern layer whose direct source is a PianoRoll reaches an unsupported-editor notice. Editing the source in place should change the notes at every active step without recreating the Pattern.

## What Changes

- Open the existing Piano Roll editor from header and cell commands for a direct Pattern row source. Keep the outer triggers and the row's own selection distinct from the inner notes.
- Expose a row-qualified PianoRoll projection and operation alongside placed-roll APIs. Reuse validated note, field, clipboard and roll settings behavior and existing project history.
- Preserve current placed-only playback and audition eligibility. Exclude nested descendants, linked definitions, other families and destinations from this first Phase 253a slice.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` extends typed roll editing to a direct Pattern row source.
- `desktop-workbench` routes Pattern source commands to Piano Roll controls.

## Impact

Portable project editing, WASM and JS bindings, GPUI Score and history coordination, tests and evidence. No XML schema, engine, host permissions, packaging or release-default change.
