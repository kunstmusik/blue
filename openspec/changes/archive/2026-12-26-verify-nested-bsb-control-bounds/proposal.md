## Why

Composers use the same BlueSynthBuilder interface to perform and design instruments and effects. A change in text metrics can leave a control visible but unreachable, or enlarge a nested group twice. The earlier bank study predates the desktop typography changes and does not isolate sibling controls that set different edges of a group.

## What Changes

- Verify configured dimensions, resolved frames, actual paint and input separately on the existing project instrument and effect surfaces. Cover nested groups, a missing bold italic face, small authored text, a wide knob caption, dropdown choices, XY readouts, line selectors and clipped bank members.
- Exercise scrolling, zoom, group navigation, cancellation, preset recall and undo. Correct only demonstrated inconsistencies at the owner of the shared geometry.
- Keep detached library editing, model changes, audio and new font services outside this check.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` strengthens the BSB group and text bounds requirement for mixed controls in design and performance.

## Impact

GPUI BSB layout and interaction tests, matched desktop studies and desktop evidence. No new file format, execution permission, dependency or packaging change.
