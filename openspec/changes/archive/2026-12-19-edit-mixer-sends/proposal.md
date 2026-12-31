# Phase 62 — Mixer sends

## Why

A stored send can be moved or bypassed, but the user cannot add one or adjust the wet signal from the GPUI mixer.

## What Changes

- Choose a destination before insertion, move a send between strips, edit destination and linear amount, and duplicate or paste independent sends.
- Apply Phase 61 graph validation to every send command, including transfer after a return rename.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers send authoring, identity and validated destination changes.
- `desktop-workbench` covers send chooser, amount gestures and clipboard commands.

## Impact

Extends the existing mixed chains and reuses Phase 58 gesture handling. Project-only clipboard and explicit rerender. No automation point authoring or live routing. Use original work in the existing license scopes. No new dependencies or assets are planned.
