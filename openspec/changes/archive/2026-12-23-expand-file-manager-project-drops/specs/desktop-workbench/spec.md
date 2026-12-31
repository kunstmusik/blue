## ADDED Requirements

### Requirement: Dropping files into a project

The workbench SHALL accept one file dragged from the File Manager or the operating system on a compatible target and apply it as one undoable edit. A refused, cancelled or stale drop MUST leave the project and its media folder unchanged. A drop MUST NOT authorize execution.

#### Scenario: Audio on a Track

- **WHEN** one supported audio file is dropped on a Track layer
- **THEN** a clip starts at the snapped beat with the duration of the file, and the import preference decides whether the media is copied

#### Scenario: Audio on a Clips bin

- **WHEN** one supported audio file is dropped on a bin
- **THEN** the bin holds an audio clip and one undo removes it

#### Scenario: Several files or an unsupported file

- **WHEN** more than one file, a folder or an unsupported format is dropped
- **THEN** a message explains the refusal and nothing changes

#### Scenario: Target changes during import

- **WHEN** the project or target changes before the import finishes
- **THEN** no clip is inserted and a newly copied file is removed

#### Scenario: Blue XML file

- **WHEN** an instrument, UDO, sound object or effect file is dropped on its matching list
- **THEN** a detached copy is inserted, and a file with other content is refused

#### Scenario: Project file

- **WHEN** a `.blue` file is dropped on the workbench
- **THEN** it opens in a new window without any script or audio grant and the current project is untouched
