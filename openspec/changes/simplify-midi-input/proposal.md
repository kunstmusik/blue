# Simplify MIDI input

## Why

A composer enabled MPKmini2 and saved startup preferences, but Rescan consumed restoration and the hidden panel still required a second scan and manual connection. Ordinary editing could disconnect a working keyboard.

## What Changes

Use midir on all desktop targets. Keep one application connection per chosen device, with independent project routing and status in Settings. Replace the two device checkboxes with one explicit opt-in. Preserve release and stale input protections.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — remember approved devices, decouple hardware from editors and protect managed notes across project, run and mapping changes.

## Impact

Blue desktop, blue-host MIDI feature, Linux ALSA dependencies, CI, device settings and platform qualification. No XML, engine protocol or project history format changes.
