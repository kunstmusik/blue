## ADDED Requirements

### Requirement: Rust desktop beta delivery

Blue SHALL derive Rust desktop beta releases from the desktop Cargo version and a matching immutable beta tag, using distinct beta and tester installations. Only the release environment MAY publish after verifying all packages, revision, manifest and SHA-256 checksums.

#### Scenario: Rehearsal

- **WHEN** a maintainer runs the release workflow manually on develop
- **THEN** it verifies four native packages and release metadata without creating or publishing a release

#### Scenario: Approved beta

- **WHEN** a matching new beta tag passes qualification
- **THEN** the publisher verifies and publishes the macOS arm64 DMG, Windows x64 EXE, Linux x64 DEB and AppImage, checksums and manifest as a GitHub prerelease

#### Scenario: Publication refusal

- **WHEN** the version disagrees, a release already exists or the assets fail validation
- **THEN** the workflow refuses publication and preserves existing releases
