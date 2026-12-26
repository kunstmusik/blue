## ADDED Requirements

### Requirement: Configure project rulers and playhead formats

The desktop SHALL offer a combined selector for all ten SMPTE choices on existing projects, including independent Primary and Secondary playhead menus with Sync to Ruler.

#### Scenario: Choose an explicit playhead format

- **WHEN** the composer selects 59.94 fps drop-frame for Secondary
- **THEN** Secondary displays SMPTE and only an explicit SMPTE mode checks the project pair
- **AND** undo restores the project format while keeping the local readout mode

#### Scenario: Cancel a ruler draft

- **WHEN** the composer changes the primary format and dismisses Ruler Configuration
- **THEN** no edit enters history and both rulers retain their original settings
