## ADDED Requirements

### Requirement: File sources and project reversion

The desktop SHALL open supported sources without overwriting them and confirm a destructive reload of a saved project.

#### Scenario: Source import

- **WHEN** the user accepts an eligible example or Csound source
- **THEN** a new editable project opens with a separate save destination

#### Scenario: Project reversion

- **WHEN** the confirmed current document can be reloaded
- **THEN** the new session uses the disk contents with fresh history and playback stopped

#### Scenario: Rejected replacement

- **WHEN** loading fails or the request becomes stale
- **THEN** pending work is retained
