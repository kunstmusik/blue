## Why

A matching layout test can miss a clipped paragraph or a different painted control. The two desktops need repeatable evidence for the same project state.

## What Changes

Compare GPUI offscreen captures and historical Electron renderer views from the same fixture. Use the existing audit drivers. Preserve native display and focus checks separately.

## Capabilities

### Modified Capabilities

- `rust-development` — Matched desktop visual acceptance.

## Impact

Opt-in verification and engineering evidence. Preserve the installed product and existing release decisions.
