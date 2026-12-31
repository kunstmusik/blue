## ADDED Requirements

### Requirement: Project live dynamic automation on the Score clock

For a qualified Mixer control added during ordinary Score playback the model SHALL project an enabled automation lane against that pass, distinguish a constant hold from a release, and reject mismatched ownership or parameter domain.

#### Scenario: Keep the pass time

- **WHEN** an eligible lane is assigned, edited, undone or released
- **THEN** projection uses the original render range, curve, resolution and tempo, including a lane with one fixed value

#### Scenario: Decline a changed target

- **WHEN** the supplied control belongs to a different item, parameter or project, or the lane is no longer eligible
- **THEN** the proposal cannot redirect automation to a different owner

#### Scenario: Release after an unrelated refusal

- **WHEN** a gate refresh observed a rejected route and the composer restores the original site before releasing its existing automation
- **THEN** the model may project the release for the independently confirmed owner on the original clock
- **AND** a stale projection alone cannot assign a new lane or admit an unrelated graph

#### Scenario: A preview needs a new routing image on commit

- **WHEN** an unrelated dynamic control previews during the Send curve and the full routing image cannot be published
- **THEN** an actual committed amount change reports deferral and an unchanged amount creates no extra write
