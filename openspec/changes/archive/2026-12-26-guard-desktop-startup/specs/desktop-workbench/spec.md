## ADDED Requirements

### Requirement: Desktop startup and terminal service lifetime

Blue SHALL observe every initial window result and avoid running saved remote listeners before the first usable window. It SHALL unwind an unusable startup through bounded service cleanup. Unix signal termination SHALL preserve published recovery data and request render cancellation without treating termination as consent to save or discard.

#### Scenario: All launch windows fail

- **WHEN** no requested document or Welcome window opens and there is no surviving window
- **THEN** Blue reports startup failure, retires started services and exits unsuccessfully

#### Scenario: A window survives

- **WHEN** another startup window fails before or after a successful open
- **THEN** the healthy window remains usable and saved controls start at most once

#### Scenario: Terminate a session

- **WHEN** SIGINT or SIGTERM reaches the macOS or Linux desktop
- **THEN** Blue requests terminal cleanup once, fences late listener startup and bounds the wait even if a worker stalls
- **AND** normal Quit remains subject to its existing save and cancellation decisions
