## ADDED Requirements

### Requirement: Track instrument menu and editor

The instrument button of a Track SHALL offer Edit Instrument, Use New Instrument, Cut, Copy and Paste. The editor SHALL provide the same editing as the Orchestra for the instrument's type.

#### Scenario: Create an instrument

- **WHEN** a user chooses an instrument type under Use New Instrument
- **THEN** the Track owns a new instrument of that type after one undoable step

#### Scenario: Edit an instrument

- **WHEN** a user chooses Edit Instrument or double-clicks the button
- **THEN** the Track's instrument opens in its own window, and an open window for that Track is brought forward instead

#### Scenario: Cut and paste

- **WHEN** a user cuts a Track instrument and pastes it on another Track or in the Orchestra
- **THEN** the target has an independent copy and the first Track has none

#### Scenario: Instrument goes away

- **WHEN** the Track or its instrument is removed or the project closes
- **THEN** the editor window closes and cannot change another instrument
