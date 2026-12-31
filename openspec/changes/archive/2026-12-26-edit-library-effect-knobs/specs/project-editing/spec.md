## ADDED Requirements

### Requirement: Detached manual effect knob values

The portable resource editor SHALL prepare a single validated replacement from manual knob edits, supported parent fields and existing private opcode edits on the same immutable effect. Preparation SHALL leave the source intact.

#### Scenario: Change a bound value

- **WHEN** a valid change to a uniquely bound manual knob is saved and reloaded
- **THEN** the widget and fixed parameter carry the new value while identities, dormant line points, enabled state, port counts and unrelated authored content survive
- **AND** returning to the original displayed value alone produces no change even if the original fixed parameter differs

#### Scenario: Reject unsafe edits

- **WHEN** a request targets an automated, ambiguous, unbound or unsupported control, supplies an invalid value, repeats a target, uses an edit from another resource or includes invalid companion fields
- **THEN** preparation rejects the request without exposing a partial replacement

#### Scenario: Compare independent gain inserts

- **WHEN** a composer pastes a 0.25 gain before the fader, saves the library gain at 0.5 and pastes the saved version after the fader
- **THEN** the first copy retains its value and the copies have independent effect and parameter identities through project undo, redo and reload
- **AND** for a controlled linear stereo signal the second insertion halves the offline peak within PCM quantization tolerance while preserving pitch and trailing silence
