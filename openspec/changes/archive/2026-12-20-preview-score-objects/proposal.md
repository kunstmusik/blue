## Why

Let composers inspect generated score text for the selected object, hear a note during editing and adjust the roll view locally.

## What Changes

- Add a read-only Generated Score preview for GenericScore, PianoRoll and PatternObject with focused generation and selection tests.
- Implement and verify independent Piano Roll audition and release across lifecycle changes.
- Match local Piano Roll zoom shortcuts and directional bounds. Verify serialization, history, focused dispatch and app zoom independence.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Score Object Test and Piano Roll interaction.

## Impact

Use object-local generation for the supported host-free editors, including validated preview drafts. Test has no audio side effects. Audition requires an eligible Project Audio session with scoped cancellation and release. Route local Piano Roll timing and row size through typed project history. Preserve app zoom and guard inactive frames, text inputs and unrelated selections.
