## ADDED Requirements

### Requirement: Project-scoped audio observations for panning

A desktop project SHALL use only its explicitly granted native audio root for Track layout observations and clip playback preparation. That grant SHALL be independent of Java and script execution and stay outside saved project data.

#### Scenario: Local audio without a script runtime

- **WHEN** a user provides an audio root for a project with supported Track clips and explicitly plays it
- **THEN** metadata and playback resolve the same authorized sources on a worker without invoking script runtimes or granting other projects access

#### Scenario: No usable grant

- **WHEN** access is absent, a resolved path escapes the root or a late answer belongs to a replaced or retargeted project
- **THEN** no unauthorized metadata is used and playback cannot fall back to a stale result. The saved project remains editable
