## ADDED Requirements

### Requirement: Score gesture routing and persistence decision

Blue SHALL distinguish Score magnification from layer height and application scale.

#### Scenario: Interior anchor

- **WHEN** a zoom gesture is accepted away from a scroll limit
- **THEN** the beat under the pointer stays within one rendered pixel and follow state is preserved

#### Scenario: Device coverage

- **WHEN** only a synthesized Ctrl event was tested
- **THEN** physical pinch and wheel verification stay open
