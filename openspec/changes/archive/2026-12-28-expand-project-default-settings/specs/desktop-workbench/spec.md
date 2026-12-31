## ADDED Requirements

### Requirement: Project default score and UDO settings

Program Settings SHALL configure and persist the default layer group type, default layer height, default UDO style, primary and secondary ruler time bases, snap state and value, and SMPTE format for new projects and newly added UDOs.

#### Scenario: New project uses Track or SoundObject layer group and height

- **WHEN** a user selects Track Layer or SoundObject Layer and a default layer height in Project Defaults and creates a new project
- **THEN** the new project opens with that root layer group type and layer height, reloads with zero diagnostics, and has no orphaned mixer track groups

#### Scenario: New project uses ruler, snap, and SMPTE defaults

- **WHEN** a user configures primary ruler, secondary ruler enabled and time base, snap enabled and value, and SMPTE format (including drop-frame) and creates a new project
- **THEN** the new project opens with matching ruler formats, snap settings, and SMPTE rate/drop-frame behavior

#### Scenario: New UDO uses Default UDO Style

- **WHEN** a user changes Default UDO Style and adds a new UDO
- **THEN** the new UDO is created in the configured style

#### Scenario: Persistence, cancel, and reset

- **WHEN** a user cancels edits, applies edits and reloads, or resets Project Defaults
- **THEN** Cancel discards unsaved edits, Apply persists them across restart without disturbing other settings, and Reset restores Electron defaults and omits the default object from disk
