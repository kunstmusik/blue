## ADDED Requirements

### Requirement: Preserve shared input voices through dynamic Mixer gestures

Blue SHALL retain managed input and the identity of each qualified shared voice through Mixer routing and Undo. At a confirmed change each source SHALL use its intended route with no duplicate trigger or lost release.

#### Scenario: Independent voices

- **WHEN** a supported managed input note sounds during a live Mixer route change and a second source is triggered
- **THEN** the captured tones follow the route independently and releasing one does not stop the other

#### Scenario: Replay

- **WHEN** the session stops and restarts
- **THEN** the new session uses the project state and rejects callbacks or pending releases for the retired session
