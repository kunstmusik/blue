# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Project playback through an owned engine session

Play SHALL start supported editable projects with their committed Score and active parameter automation. The workbench MUST present capability, compilation and startup failures and release the session on Stop, completion, failure or close. A fallback MUST preserve the requested sound and transport.

#### Scenario: Perform an authored curve

- **WHEN** a user plays a project with an enabled supported gain curve
- **THEN** the first block uses the value at the selected start and subsequent output follows the curve without substituting a fixed value

#### Scenario: Follow and repeat a committed range

- **WHEN** a user plays a nonzero range containing a tempo change with Loop and Follow enabled
- **THEN** the beat and time readouts and playhead follow engine frames. Each cleanly completed pass with positive progress applies the same range and automation from its beginning, with fresh meter attribution

#### Scenario: Fail a pass with Csound errors

- **WHEN** Csound returns a terminal result and reports performance errors after making positive progress
- **THEN** the desktop reports failure and does not start another pass

#### Scenario: Preserve measured levels on the server

- **WHEN** a project with enabled meters has a short overload or two distinct returns with colliding meter export names
- **THEN** readings use actual Csound full scale, retain the short peak under delivery pressure and stay attributed to the correct return. An unavailable equivalent stream uses a compatible fallback only if it preserves the requested sound, automation and meter behavior

#### Scenario: Reject stale startup or meters

- **WHEN** the user stops, closes, changes the startup revision or requests a new run while startup or an observation is outstanding
- **THEN** the retired result cannot start playback, move the display or populate Mixer meters for another run

#### Scenario: Recover from unavailable playback

- **WHEN** the engine fails startup or lacks capabilities needed for an authored curve
- **THEN** the desktop gives an actionable Output diagnostic, releases the failed session and permits explicit retry. The project remains editable and saveable
