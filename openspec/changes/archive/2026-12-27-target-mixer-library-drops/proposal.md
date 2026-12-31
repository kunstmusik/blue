## Why

The Mixer can append and drop after a row but has no Library drop destination before the first entry.

## What Changes

Resolve Library effect copies at the hovered row boundary and focus the new copy.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Resolve Library effect copies at the hovered row boundary and focus the new copy.

## Impact

Phase 305g uses the portable paste-effect-before-mixer-entry change and existing GPUI Mixer chains. File imports, internal moves, normal clipboard paste and audio delivery retain their own contracts.
