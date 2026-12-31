## ADDED Requirements

### Requirement: Disk Render output settings

Program Settings SHALL persist file format, sample format, peak, dither, header rewrite, message level, display, advanced option and Render and Open command values outside project files, and SHALL refuse unsupported combinations without losing the draft.

#### Scenario: Apply and restart

- **WHEN** a user applies valid Disk Render output settings and restarts Blue
- **THEN** the saved values return and later renders use them

#### Scenario: Older profile

- **WHEN** Blue opens a profile saved before these settings existed
- **THEN** existing values load and the new settings use Electron's defaults

#### Scenario: Unsupported combination

- **WHEN** a user applies a sample format that the enabled file format cannot store
- **THEN** Settings names the conflict, keeps the draft and leaves the saved profile unchanged

#### Scenario: New project defaults

- **WHEN** a user changes the message levels or advanced options and creates a project
- **THEN** the new project starts with those values and open projects are unchanged

### Requirement: Render and Open command

Render to Disk and Open SHALL run only the command configured in Program Settings, without a shell and with `$outfile` replaced by the published path. It SHALL reveal the file when no command is configured.

#### Scenario: Configured command

- **WHEN** a render started by Render to Disk and Open is published and a command is configured
- **THEN** the program starts once with the published path as a single argument, including when it contains spaces

#### Scenario: Launch failure

- **WHEN** the program cannot start or exits with an error while the render dialog is open
- **THEN** the dialog reports the failure and the completed file remains

#### Scenario: No launch

- **WHEN** the render fails, is cancelled or was started by another render command
- **THEN** no external program starts

#### Scenario: Project content

- **WHEN** a project file contains command text
- **THEN** that text never supplies or changes the external program

## MODIFIED Requirements

### Requirement: Render to Disk and CSD export

The desktop SHALL export the disk profile CSD or render supported projects to verified audio in the container selected by the output extension or Program Settings.

#### Scenario: Successful rendering

- **WHEN** a valid render finishes
- **THEN** the chosen new file contains verified audio and the project stays unchanged

#### Scenario: Extension and setting

- **WHEN** the output name has a recognized audio extension
- **THEN** the file uses that container, and a name without a recognized extension uses the configured format

#### Scenario: Unsupported output

- **WHEN** the selected container cannot store the configured sample format
- **THEN** Blue explains the conflict before starting the engine

#### Scenario: Failure or cancellation

- **WHEN** the render is cancelled or a conflicting destination appears
- **THEN** an existing file survives and private staging is cleaned up

### Requirement: Render completion actions

Blue SHALL offer Render to Disk and Play and Render to Disk and Open beside Render to Disk.

#### Scenario: Completion

- **WHEN** the selected destination is published
- **THEN** the requested action uses that completed file once

#### Scenario: Playable output

- **WHEN** Render to Disk and Play is requested with an output that the Audio Player cannot read
- **THEN** Blue explains the limit before rendering

#### Scenario: Cancellation

- **WHEN** publication fails or is cancelled
- **THEN** no playback, reveal or external command occurs
