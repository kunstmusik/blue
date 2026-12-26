## Why

Phase 136 covered keyboard notes and offline playback on a single host. Logical characters, physical keys and composed text can diverge on other layouts.

## What Changes

Establish the supported layout behavior for notes and shortcuts without changing the Tracker file format, global shortcuts or device MIDI.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Tracker will follow Electron’s note and shortcut interpretation on qualified keyboard layouts while respecting text input ownership.

## Impact

Phase 204b affects the GPUI desktop workflow. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
