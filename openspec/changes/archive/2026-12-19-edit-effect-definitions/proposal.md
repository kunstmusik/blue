# Edit effect definitions in the Mixer

## Why

The performance window changes values immediately. Definition work needs an explicit OK or Cancel boundary so an instrument author can try interface, code and port changes together.

## What Changes

- Open Edit Effect Definition on a real project insert from the Mixer menu. Match the Electron dialog, name, input and output counts, style, tab strip, code preview and comments. Display existing UDOs read-only until shared UDO authoring.
- Stage shared BSB interaction and interface design in an isolated draft. Check target, project, revision and presentation. Commit accepted changes once and discard cancelled and stale submissions.
- Exercise definition and knob changes, layout design, duplicate names, invalid text or ports, undo/redo, save and reopen, cancellation and playback invalidation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` adds Project effect definition dialog.

## Impact

GPUI desktop only. No new XML, library access or runtime protocol. UDO content remains readable and preserved.
