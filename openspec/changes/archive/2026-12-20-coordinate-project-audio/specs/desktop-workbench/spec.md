## ADDED Requirements

### Requirement: Shared managed playback ownership

The desktop SHALL coordinate eligible Score playback with powered project input on the same engine pass.

#### Scenario: Powered join

- **WHEN** the user plays an eligible score while project input is ready
- **THEN** Score joins the existing pass with input available and a stale request cannot target another pass

#### Scenario: Independent input release

- **WHEN** input is released or panicked while the score participates
- **THEN** the application releases input notes without starting another engine or restarting Score
