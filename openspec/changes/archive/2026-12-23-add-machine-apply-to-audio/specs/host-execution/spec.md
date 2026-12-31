## ADDED Requirements

### Requirement: Replace a Machine instrument in a running pass

The host SHALL replace the generated instruments of one Machine in a running pass without stopping it, or leave every instrument unchanged.

#### Scenario: Apply changed code

- **WHEN** a Machine's instrument code is changed and applied while its note sounds
- **THEN** the sounding note finishes with the old code and the next note uses the new code

#### Scenario: Rejected code

- **WHEN** the engine rejects the replacement
- **THEN** playback continues, the old instrument stays in use and the message is reported

#### Scenario: A loop cannot start with the applied code

- **WHEN** a loop repeat does not start after a replacement
- **THEN** it repeats the previous instrument once, reports the Machine as not applied and keeps later control edits

#### Scenario: Change that needs a new Play

- **WHEN** the change adds a control, a table or global code
- **THEN** nothing is sent and the user is told to stop and play again

#### Scenario: Stale result

- **WHEN** the pass ends or the Machine changes before a replacement is ready
- **THEN** the result is discarded
