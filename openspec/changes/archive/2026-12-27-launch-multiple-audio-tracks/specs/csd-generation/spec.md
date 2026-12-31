## ADDED Requirements

### Requirement: Audio scene preparation

Blue SHALL qualify each occupied cell of an eligible audio-only graph and preserve its Track, finite Original stereo excerpt and One Shot or Loop mode independently of cell order.

#### Scenario: Separate Track bindings

- **WHEN** two eligible cells in a scene use different Tracks and durations
- **THEN** each finite reader addresses the intended Track and excerpt after canonical reload

#### Scenario: Invalid sibling

- **WHEN** any recording needs an unsupported profile or a Loop period fails qualification
- **THEN** Check Playback identifies the blocker and launch refuses the graph before capturing any media

#### Scenario: Meter grid capacity

- **WHEN** the grid contains 1024 valid meter points
- **THEN** preparation preserves the full grid and one more point causes Check Playback and launch to report a capacity error before any media request
