# Edit BlueSynthBuilder instruments in Orchestra

## Why

BlueSynthBuilder assignments need a playable instrument surface and editable code. A stored width or height can describe one part of a widget. Using it as the entire control would clip captions, values and nested groups.

## What Changes

- Extend reversible instrument drafts to include BlueSynthBuilder code, always-on code, globals and comments. Preserve Generic editing, existing assignments, read-only UDO inspection and safe wire compatibility.
- Open Orchestra on an Interface, Code and UDO tab set. Lay out authored widgets with their additional chrome, provide scrolling and handle nested knob gestures through project history.
- Check real and synthetic projects for bounds, hit testing, cancellation, stale targets, undo, redo, reload and a changed offline render.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — BlueSynthBuilder instrument workbench.
- `project-editing` — BlueSynthBuilder instrument drafts.

## Impact

Portable instrument operations and JS types, GPUI project drafts, Orchestra and reusable control layout. No new host, serialization format or dependency.
