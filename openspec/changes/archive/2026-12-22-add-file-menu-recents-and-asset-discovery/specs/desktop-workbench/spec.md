## ADDED Requirements

### Requirement: File menu Recent Projects submenu

The application File menu SHALL include a `Recent Projects` submenu after `Render to Disk and Open` that stays synchronized with `RecentProjects` across concurrent windows, disambiguates duplicate names, opens valid selections, and provides `Clear Recent`.

#### Scenario: Empty recent list

- **WHEN** no recent projects are recorded
- **THEN** `File → Recent Projects` contains only a disabled `No Recent Projects` item

#### Scenario: Populated list and disambiguated labels

- **WHEN** recent projects exist including duplicate basenames or distinct native spellings of the same directory
- **THEN** `File → Recent Projects` lists up to 10 entries in most-recent-first order using single-line disambiguated labels, followed by a separator and `Clear Recent`

#### Scenario: Opening a valid or stale recent project

- **WHEN** a user selects a recent project from `File → Recent Projects`
- **THEN** a valid editable project replaces `Welcome` in place or opens a new `Workbench` window and moves to the top, while a stale or invalid project shows an alert without opening a broken window or altering the list

#### Scenario: Clearing recent projects and persistence failure

- **WHEN** a user invokes `Clear Recent`
- **THEN** the list clears, persists as empty, and updates open `Welcome` windows and `File → Recent Projects` back to `No Recent Projects`; if persistence fails, the previous confirmed list is restored and an error alert is shown

#### Scenario: Concurrent menu synchronization

- **WHEN** another window records, forgets, or clears a recent project
- **THEN** both the application menu `Recent Projects` submenu and the non-macOS `File` dropdown reflect the updated list without disturbing `PlaybackChecks`

### Requirement: Automatic missing-audio asset discovery on project open

Opening a saved editable project with an authorized `audio_root` SHALL scan its repairable audio references in the background and open `Locate Missing Audio Files` pre-populated only when at least one reference is unresolved.

#### Scenario: Missing audio triggers pre-populated dialog

- **WHEN** a saved editable project with an authorized `audio_root` opens and one or more repairable audio references are missing on disk
- **THEN** `Locate Missing Audio Files` opens automatically with those unresolved paths without requiring `Tools → Missing Audio Assets…`, and relinking commits a single undoable history step

#### Scenario: Healthy, unauthorized, or read-only project stays silent

- **WHEN** a project opens with all audio references present, no repairable references, no `audio_root`, or in read-only mode
- **THEN** no missing-audio dialog opens automatically

#### Scenario: Stale or superseded discovery is cancelled

- **WHEN** the project revision changes, the window closes or replaces its root, a manual repair opens, or another modal opens before the background scan finishes
- **THEN** the discovery scan is cancelled or ignored and no stale dialog appears
