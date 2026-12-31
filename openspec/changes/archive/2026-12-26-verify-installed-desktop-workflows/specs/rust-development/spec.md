## ADDED Requirements

### Requirement: Verify installed native desktop workflows

Desktop test packaging SHALL distinguish staging, executable startup and installed runtime checks. The delivered binary SHALL independently check its release metadata and local resources, exercise project persistence and verify rejection of an incompatible engine report. Checks SHALL use disposable isolated profiles, fixed inputs and no device, network, user project or script access.

#### Scenario: Verify a delivered application

- **WHEN** CI checks a mounted, installed or extracted desktop package
- **THEN** the packaged executable confirms its version and required resources and saves a modified copy of a fixed project that reopens with the change while the original remains unchanged
- **AND** any missing required asset, unexpected result or timeout fails the check

#### Scenario: Reject an incompatible engine report

- **WHEN** the packaged executable loads the controlled project and receives a report with an incompatible protocol
- **THEN** the production decoder rejects that protocol specifically and the same project remains editable and can be saved and reopened
