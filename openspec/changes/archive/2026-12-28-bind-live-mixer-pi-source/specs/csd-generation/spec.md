## ADDED Requirements

### Requirement: Bind a live stock gain to one numeric source definition

On an eligible ordinary ordered stereo Score pass starting with a single standalone numeric M_PI definition and otherwise independent sources, the isolated Master Pre stock gain SHALL use the effective startup constant. The presence of this definition SHALL NOT authorize other processor families.

#### Scenario: Source override

- **WHEN** an unchanged startup definition supplies a supported decimal value and the user inserts the qualified gain
- **THEN** the left signal uses that value after adoption and the right remains dry

#### Scenario: Dependency changes after playback starts

- **WHEN** the definition is changed or removed
- **THEN** the pass does not adopt a gain using the edited interpretation
- **AND** restoring the original definition permits a subsequent qualified edit

#### Scenario: Keep earlier commits and manual routing independent

- **WHEN** a valid insert is queued before the user edits Global Orchestra
- **THEN** its ordered snapshot can still publish with the original startup value
- **AND** while the definition matches, qualified Subchannels and manual Send edits continue to route through Master last
