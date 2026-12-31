## ADDED Requirements

### Requirement: Exchanged composition audio

Blue SHALL verify audio independently of document exchange.

#### Scenario: Measured output

- **WHEN** both copies render
- **THEN** evidence includes channel, duration, frequency, level and silent-window comparisons

#### Scenario: Cancellation

- **WHEN** a render is cancelled
- **THEN** the prior destination survives and the next render can complete
