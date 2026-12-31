## Why

Dragging an existing project effect onto a Mixer chain currently copies it. Composers need to reposition the same effect or Send while keeping its controls, automation and editor attached. This is the desktop part of [Phase 262](../../roadmap.md#dynamic-mixer-gesture-parity).

## What Changes

- Use row halves for before and after drops and open chain space for append, including empty lists.
- Offer destination and position by menu and Alt+M for effects and Sends. Retain Push Up, Push Down and Alt+Arrow.
- Follow the committed entry and protect against foreign, stale and cancelled gestures. Preserve independent library, file and clipboard transfers.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Move an existing Mixer entry by pointer or keyboard with one reversible project command.

## Impact

The GPUI Mixer consumes the portable position-aware move. The change makes no new audio admission, engine, schema or host service claims. Track those separately in the [gesture matrix](../../specs/desktop-workbench/live-mixer-gestures.md).
