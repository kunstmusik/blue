## ADDED Requirements

### Requirement: Example projects from the user's copy

Blue SHALL keep a copy of its bundled examples in a folder that the user can write to and open examples from that copy. An update of the copy SHALL NOT replace or remove a file that the user changed.

#### Scenario: First use

- **WHEN** a user chooses Open Example Project for the first time
- **THEN** the examples are copied and a file selector opens in the copied folder

#### Scenario: Open and save

- **WHEN** the user chooses an example
- **THEN** the copied file opens as an editable project, finds its audio files and is updated by Save

#### Scenario: Update

- **WHEN** a new version of Blue has different examples and the user accepts the update
- **THEN** new and unedited examples are updated and the user's changed files stay

#### Scenario: Copy fails

- **WHEN** the examples cannot be copied completely
- **THEN** a message gives the reason and no partial library is used

## MODIFIED Requirements

### Requirement: File sources and project reversion

The desktop SHALL open supported sources without overwriting them and confirm a destructive reload of a saved project.

#### Scenario: Source import

- **WHEN** the user accepts an eligible Csound source
- **THEN** a new editable project opens with a separate save destination

#### Scenario: Project reversion

- **WHEN** the confirmed current document can be reloaded
- **THEN** the new session uses the disk contents with fresh history and playback stopped

#### Scenario: Rejected replacement

- **WHEN** loading fails or the request becomes stale
- **THEN** pending work is retained
