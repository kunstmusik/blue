## Why

Convert MIDI file tracks into playable, editable notes independently of device input.

## What Changes

- Read MIDI and present the conversion before accepting a new project.
- Verify notes, tempo changes, XML and CSD generation, source preservation and cancellation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Standard MIDI file import.

## Impact

Use bounded native parsing for format 0 and 1 with PPQ time, preserving channel order, tempo and note-off behavior. Start from Electron’s standard untrimmed instrument 1 configuration.
