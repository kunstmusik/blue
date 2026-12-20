# Host Execution Delta

## ADDED Requirements

### Requirement: Authorized compilation for project playback

A desktop Play request SHALL prepare the ordinary Score, runtime parameter bindings and requested meter bindings from the same committed project and authorized host session. Existing Java and audio grants MUST remain independent and project-scoped. The desktop MUST NOT gain JavaScript access.

#### Scenario: Play without host services or meters

- **WHEN** the user plays an editable project that requires no host services and has meters disabled
- **THEN** the current committed Score and its enabled automation still prepare for playback

#### Scenario: Play with authorized host services

- **WHEN** a project needs a supported host service during Play
- **THEN** one session invokes each required callback once in normal compile order, including distinct calls to the same service. The prepared playback bindings refer to the same orchestra and Score as the generated result

#### Scenario: Failed or cancelled preparation

- **WHEN** a required grant is missing, the service fails or the request is cancelled
- **THEN** the host rejects the result and releases acquired resources. No partial performance starts and the saved project data remains available
