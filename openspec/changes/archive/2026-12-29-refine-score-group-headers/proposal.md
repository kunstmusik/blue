# Proposal

## Why

The Sound group prefix crowds out the composer's name. Group processors sit beside a layer creation target, and repeated tall spacers take space from the Score.

## What Changes

- Show muted, directly editable Sound group names and a separate group processor control in visible headings.
- Keep hidden default group processors accessible from Root. Preserve Pattern, Track and nested scope behavior.
- Tighten both spacer columns and reveal only a centered plus on hover. Match the opposite heading band to the canvas.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Score layer headers and direct layer creation from the Score.

## Impact

GPUI timeline rendering, gestures and headless checks. Reuse Score Manager, existing typed history operations and processor dialogs. No model, XML, host, dependency or license changes.
