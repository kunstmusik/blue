## ADDED Requirements

### Requirement: Check Playback for a selected scene or occupied cell

Blue SHALL offer Check Playback for a selected scene or occupied cell while transport is idle.

#### Scenario: Scoped workspace action

- **WHEN** the composer chooses Check Playback for an occupied cell or scene while playback is idle
- **THEN** Blue SHALL report the selected target’s native launcher compatibility without starting audio
- **AND** Blue SHALL discard a superseded result when its document, selection or frame changes

#### Scenario: Read the result in a constrained window

- **WHEN** a supported clip passes the check in a 900 × 650 content area at 120% zoom with the default layout
- **THEN** Output identifies the target and displays short separate lines for the check result and outstanding launch work
- **AND** the wrapped Score control stays visible above the grid without changing the document or transport
