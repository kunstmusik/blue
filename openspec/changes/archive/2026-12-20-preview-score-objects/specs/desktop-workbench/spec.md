## ADDED Requirements

### Requirement: Score Object Test and Piano Roll interaction

The desktop SHALL separate generated score inspection, temporary note audition and local Piano Roll magnification.

#### Scenario: Test a score object

- **WHEN** a supported editor requests Test
- **THEN** show the selected object's generated score or a diagnostic without starting audio or changing project history

#### Scenario: Audition a pitch

- **WHEN** a user auditions a pitch in an eligible running session and then releases or cancels it
- **THEN** retire that audition without redirecting it to another project or run

#### Scenario: Audition selected ScoreObjects

- **WHEN** Playback → Audition ScoreObjects is invoked with an eligible Score selection
- **THEN** play a disposable selection with looping off, protect exclusive rendering and leave the project and its generated CSD intact

#### Scenario: Change roll magnification

- **WHEN** the focused Notes canvas receives an eligible local zoom shortcut
- **THEN** change the appropriate roll dimension through history without changing application magnification
