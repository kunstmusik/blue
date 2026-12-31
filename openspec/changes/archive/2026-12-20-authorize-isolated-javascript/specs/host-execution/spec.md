## ADDED Requirements

### Requirement: Bounded project JavaScript sessions

Blue SHALL require a separate explicit JavaScript grant for a trusted project and isolate the native VM from host services.

#### Scenario: No implicit authorization

- **WHEN** a project is opened normally or only Java or local audio was granted
- **THEN** no JavaScript runs

#### Scenario: Exhaustion

- **WHEN** a script exceeds a limit or the request is cancelled
- **THEN** the operation fails without publishing a partial program and the next fresh session works

## MODIFIED Requirements

### Requirement: Authorized compilation for project playback

A desktop Play request SHALL prepare the ordinary Score, runtime parameter bindings and requested meter bindings from the same committed project and authorized host session. Java, JavaScript and audio grants MUST remain independent and project-scoped. Desktop JavaScript MUST require an explicit grant and use a bounded, cancellable native session without access to host services.

#### Scenario: Play without host services or meters

- **WHEN** the user plays an editable project that requires no host services and has meters disabled
- **THEN** the current committed Score and its enabled automation still prepare for playback

#### Scenario: Play with authorized host services

- **WHEN** a project needs a supported host service during Play
- **THEN** one session invokes each required callback once in normal compile order, including distinct calls to the same service. The prepared playback bindings refer to the same orchestra and Score as the generated result

#### Scenario: Failed or cancelled preparation

- **WHEN** a required grant is missing, the service fails or the request is cancelled
- **THEN** the host rejects the result and releases acquired resources. No partial performance starts and the saved project data remains available
