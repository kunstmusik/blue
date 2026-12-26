## ADDED Requirements

### Requirement: Resolve authored audio within the granted folder

The native host SHALL use the same authorized local lookup for discovery, waveform reads, playback, rendering and relink validation. Project data and environment settings MUST NOT authorize file access or rewrite authored references.

#### Scenario: Ordered local search

- **WHEN** a relative audio reference has multiple candidates inside the grant
- **THEN** the project directory precedes the grant-relative file
- **AND** only bare names can fall back to the configured or default project media directory followed by SFDIR

#### Scenario: Direct local reference

- **WHEN** a local file URI or absolute path names an authorized regular file
- **THEN** the host resolves only that file, decoding URI escapes once

#### Scenario: Untrusted references or changed grants

- **WHEN** a reference escapes the root, has a remote URI authority or the grant has been revoked
- **THEN** no unauthorized file is opened and a stale result cannot authorize relink or playback
