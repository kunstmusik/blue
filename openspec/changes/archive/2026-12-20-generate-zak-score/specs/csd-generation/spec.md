## ADDED Requirements

### Requirement: Zak channel line generation

Blue SHALL generate timed Zak channel writes, GEN07 tables and helper definitions without inserting a new zakinit.

#### Scenario: Bounded segment

- **WHEN** a render range clips a positive duration line
- **THEN** the generated helper event follows the corresponding source phases and ends within the requested range before user-authored note processors run

#### Scenario: Unrelated line

- **WHEN** a named global line resembles a Zak target
- **THEN** their generated instruments remain independent
