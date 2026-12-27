## MODIFIED Requirements

### Requirement: Apply a detached Track body to Project Audio

The focused Track body shortcut and Apply to Audio control SHALL settle pending text once through history and submit only a matching committed body. The detached editor SHALL present the visible body's relationship to the confirmed source for new notes independently of project dirtiness. A status update MUST NOT submit code or change history.

#### Scenario: Pending composition

- **WHEN** the user applies during IME composition
- **THEN** submission waits for successful settlement and a conflict leaves the draft recoverable

#### Scenario: Old editor

- **WHEN** a Track is replaced or its frame closes before completion
- **THEN** a delayed reply cannot update another editor or trigger another submission

#### Scenario: Return to the confirmed text

- **WHEN** A is confirmed, B is committed and saved without Apply and the composer types A back into the eligible Track editor
- **THEN** B shows Modified before the edit and A clears the indication without saving, committing or applying A
- **AND** undoing the draft back to B restores Modified

#### Scenario: Edit during a request

- **WHEN** B shows Applying and the composer types a different draft C
- **THEN** C shows Modified and another submission is blocked while B is pending
- **AND** success or refusal for B cannot mark C applied or failed, submit C or discard it

#### Scenario: Refusal and recovery

- **WHEN** the displayed submitted body is definitively rejected or restored to its previous version by the performer after initialization fails
- **THEN** the rejected text shows Failed with an accessible diagnostic and the previous confirmed body remains available for comparison
- **AND** correcting the text or explicitly retrying it reflects the new state without duplicating a project edit

#### Scenario: Eligibility and replay

- **WHEN** the current project pass is known to exclude Track replacement
- **THEN** the control explains Next Play and does not submit source
- **AND** stopping or replaying clears old pass indications and reopening an eligible editor uses only its own current pass
