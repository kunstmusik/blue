## ADDED Requirements

### Requirement: Reversible note resizing in placed piano rolls

The project document SHALL accept a single atomic change to the local start and duration of one ordered note in a directly placed piano roll on native and WASM hosts. The edit SHALL preserve note order, pitch, custom fields, template overrides, tuning, placement identity and all other authored data.

#### Scenario: Shorten the same note from both ends

- **WHEN** a composer changes the first 8.00 note of the beat-five placement in `examples/soundObjects/pianoRoll.blue` from local (start, duration) of (0, 4) to (0, 3) and then (1, 2)
- **THEN** each change advances the revision once, provides a reversible change to the native caller and reports a change to WASM consumers
- **AND** saved XML and both realtime and disk CSD agree with live TypeScript at each step and after canonical reload, including the generated (start, duration) pairs (5, 3), (5, 2.25) and (5.75, 1.5)

#### Scenario: Restore exact timing across a save

- **WHEN** a desktop user saves after the first resize, performs the second, undoes both edits and redoes both
- **THEN** each resize has one “Resize Piano Roll Note” history entry and each step restores the corresponding timing, order, placement identity and generated content
- **AND** the desktop project is clean exactly at the saved state
- **AND** an edit made after undo starts a new branch without reusing an obsolete revision

#### Scenario: Compile while editing in JavaScript

- **WHEN** a JavaScript consumer submits a resize during compilation
- **THEN** the wrapper cancels that compilation only when the document accepts a changed pair, returns false for a no-op and reports invalid requests as errors

#### Scenario: Keep local timing independent of the view and playback

- **WHEN** a valid edit retains a signed start, uses a positive duration shorter than the visual drag minimum or extends beyond the previous roll extent
- **THEN** the document stores the supplied times without clamping to the view or placement, and can save and reload them without an available playback engine

#### Scenario: Reject invalid timing and stale targets atomically

- **WHEN** an edit has a malformed payload, wrong document, stale revision, missing or incompatible placement, unknown index, nonfinite timing or a changed pair with nonpositive duration, nonfinite end or an end that fails to advance past the start
- **THEN** it reports an error without changing project content or revision, or disturbing the caller's undo history, saved state or pending playback
- **AND** any available redo remains usable

#### Scenario: Preserve a historical zero duration

- **WHEN** a current edit supplies the exact stored timing of a note, even one loaded with zero duration
- **THEN** it reports no change and preserves revision and the caller's history, redo and pending playback
- **AND** a subsequent valid resize can be undone to that exact original timing without making zero a valid new duration
