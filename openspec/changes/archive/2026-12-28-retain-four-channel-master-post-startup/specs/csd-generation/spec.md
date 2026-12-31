## ADDED Requirements

### Requirement: Keep saved four-channel processors available during playback

The fixed four-channel Score companion SHALL bind eligible saved Master Post gains to their original indexed processor owners at startup.

#### Scenario: Start and edit after reopening

- **WHEN** an eligible four-channel project is saved, reopened and played with an enabled Master Post gain
- **THEN** the startup result applies every lane once and the same pass accepts a compatible chain edit and reversal

#### Scenario: Withhold unverified startup

- **WHEN** the compiled owner or signal layout does not match the saved program
- **THEN** live admission fails without a narrower substitute or partial rack

#### Scenario: Revalidate a changed gain body during playback

- **WHEN** text expansion or a line break makes the compiled program differ from the qualified gains
- **THEN** the edit cannot publish the unverified program and reversing it restores eligibility
