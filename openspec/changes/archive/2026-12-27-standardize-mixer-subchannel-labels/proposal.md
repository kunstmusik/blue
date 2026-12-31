## Why

Blue uses the same Mixer bus for a main output and for a parallel Send. Calling that bus a return obscures the first use and gives the same control several names.

## What Changes

- Use Subchannel for the Mixer entity in visible labels, accessibility names, warnings and current documentation.
- Preserve authored channel names, public errors, serialized fields and identifiers. Reuse the existing labels and controls.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Consistent Mixer language across the workbench.

## Impact

Desktop text, tests, live routing messages, the guide and current capability wording. No change to parameter identity, project files or signal processing.
