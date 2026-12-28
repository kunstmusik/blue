## ADDED Requirements

### Requirement: Apply a controlled selector and gain to one live Score insert

On an eligible ordinary ordered stereo Score pass, the host SHALL preserve separate binding and value identities for one Master Pre gain and file selector comparison. The live comparison SHALL use only validated labels and SHALL NOT open, resolve or authorize the named files.

#### Scenario: A label changes without a numeric change

- **WHEN** an eligible user edit changes only the selector to a different supported value with the same length
- **THEN** the control change reaches the correct running owner even when its numeric value and position are unchanged

#### Scenario: Stage the gain together with the selector

- **WHEN** an eligible edit, Undo or Redo changes both controls
- **THEN** the host validates the complete update and stages the values on one request before publishing
- **AND** either the whole revision is confirmed or the host follows its rejection and uncertain delivery rules without blind retry

#### Scenario: Refuse an unsupported binding

- **WHEN** a replacement widget, invalid label or ineligible program cannot be matched to the running owner
- **THEN** the edit cannot reach the old installation and the previous audio is preserved

#### Scenario: Reopen a comparison with a compiled selector

- **WHEN** an ordinary pass compiles the qualified comparison from a saved project
- **THEN** the validated label is a quoted Csound literal
- **AND** the desktop defers later selector edits to the next Play without leaking an independent gain change to the old program
- **AND** attaching a string channel to an existing ordinary effect likewise prevents an old control writer from taking half of the edit
