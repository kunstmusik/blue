## MODIFIED Requirements

### Requirement: Project and raw CSD sources

The workbench SHALL distinguish the editable CSD buffer from a read-only projection of a project. It MUST show load and generation failures, suppress unavailable playback and leave project execution capabilities disabled by default. Java MUST require an explicit project grant. Only Play may run a committed project. Python Test MAY evaluate only the selected source in a fresh helper.

#### Scenario: No implicit script execution

- **WHEN** a project is opened or an assignment is selected or edited
- **THEN** neither project scripts nor an instrument preview run

#### Scenario: Open a project

- **WHEN** a supported project is opened without edit mode
- **THEN** the user can inspect its generated CSD and warnings without enabling writes or starting audio

#### Scenario: Unsupported input

- **WHEN** the reader rejects a project
- **THEN** the user sees its diagnostic and no invented score or fallback playback

#### Scenario: Standalone orchestra or score

- **WHEN** a user opens a standalone source file outside a Blue project or CSD
- **THEN** only that source opens in the editor and both the playback button and shortcut leave the engine stopped

#### Scenario: Trusted playback

- **WHEN** a user enables Java for the open project and selects Play
- **THEN** generation runs off the UI thread and only a current successful result may start the engine

#### Scenario: Cancel a pending generation

- **WHEN** playback stops, a project mutation commits or the window closes while Java generation is pending
- **THEN** the host cancels the operation and discards any late result without starting audio

## ADDED Requirements

### Requirement: Script instrument workspace

Orchestra SHALL keep Python and JavaScript instrument editing available independently of execution hosts.

#### Scenario: Open source

- **WHEN** a composer selects either script type
- **THEN** its source, UDO and global code are available without script execution

#### Scenario: Request a Python test

- **WHEN** a composer requests a test
- **THEN** only explicitly authorized execution may return generated text and stale responses cannot replace a newer editor
