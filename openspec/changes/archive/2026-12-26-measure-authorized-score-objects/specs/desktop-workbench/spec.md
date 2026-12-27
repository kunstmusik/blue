## ADDED Requirements

### Requirement: Authorized Score measurement worker

The desktop SHALL use existing project-scoped permissions and cancellation when measuring selected PolyObjects that require a runtime. Only an explicit duration action may initiate this work.

#### Scenario: Measure with current grants

- **WHEN** the owner requests objective duration for a selection that needs a host and pending edits settle successfully
- **THEN** use the authorized snapshot off the UI thread and submit a changed result once through the owning project history without starting a performer

#### Scenario: Unavailable or denied execution

- **WHEN** a required service is missing, refused or fails during generation
- **THEN** preserve all durations, report the failure and confer no new permission

#### Scenario: Discard a superseded reply

- **WHEN** the worker is cancelled or the owning session, document, revision, selection, frame, draft or grant changes before publication
- **THEN** discard the reply and retire the owned work without replacing other edits or reviving a closed editor

#### Scenario: Passive interaction

- **WHEN** a project opens, a menu checks eligibility, or history replays a measurement
- **THEN** no duration runtime starts and no permission is requested
