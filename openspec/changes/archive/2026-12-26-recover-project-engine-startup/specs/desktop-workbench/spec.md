## ADDED Requirements

### Requirement: Recover a private playback endpoint before admission

The desktop SHALL scope recovery to the first manual Project Play launch before any engine request. An endpoint startup timeout permits one automatic retry after confirmed retirement. The owner MUST show recovery status, offer Restart Audio Engine, Show Diagnostics and Cancel for an unresolved startup failure, and guard the response by current run and project state. The report MUST be copyable without exposing authored code, paths or raw engine output.

#### Scenario: Slow private listener

- **WHEN** the first private endpoint times out before admission and the owned child is reaped
- **THEN** a current Play may continue with a single fresh automatic attempt on the same prepared program and a failed attempt offers an explicit restart without a loop

#### Scenario: Lost authority

- **WHEN** the user cancels, stops, edits the project, replaces the run or closes the window before granting a restart
- **THEN** the old decision cannot start another performer

#### Scenario: Admission has begun

- **WHEN** the engine rejects Csound code or an engine mutation has an unknown outcome
- **THEN** startup recovery cannot replay that operation, project compilation, a script or a render

#### Scenario: Competing project questions

- **WHEN** another project question is active or recovery diagnostics are open
- **THEN** the owner and its detached frames serialize questions through the same lease until dismissal or loss of ownership

#### Scenario: Recovery with Output hidden

- **WHEN** manual Play recovers successfully with another editor focused
- **THEN** the transport reports recovery and confirmation without taking focus, changing panel selection or displacing project messages

#### Scenario: Unattended launch

- **WHEN** OSC or a tool requests playback
- **THEN** it cannot acquire a restart prompt or automatic recovery through the manual Play path
