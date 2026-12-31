## ADDED Requirements

### Requirement: Downloadable native Blue desktop test builds

Rust test builds SHALL verify the staged native application and distribute directly downloadable testing packages in read-only workflows. Test workflows SHALL NOT publish a release or consume signing credentials.

#### Scenario: Test a revision

- **WHEN** a pull request or development push runs on supported targets
- **THEN** the matching checks run and each successfully verified target exposes its versioned test installers

#### Scenario: Incomplete payload

- **WHEN** a required asset, validated engine or runtime library is absent
- **THEN** packaging fails before uploading the affected installer

#### Scenario: Resolve test assets

- **WHEN** the installed desktop opens with the packaged resources
- **THEN** the application resolves the sibling engine, runtime library and manual independently of the checkout
