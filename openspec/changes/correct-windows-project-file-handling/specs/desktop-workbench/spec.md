## ADDED Requirements

### Requirement: Native project identities and owned recovery replacement

The desktop SHALL recognize an explicitly opened recovery sibling through equivalent parent paths and preserve ownership checks when replacing an existing saved project or recovery snapshot with active handles.

#### Scenario: Explicit recovery through another parent spelling

- **WHEN** a project and its explicit recovery sibling are opened together through different names for the same directory
- **THEN** the project does not generate an additional automatic sibling prompt
- **AND** the explicit copy is still checked and reported independently

#### Scenario: Windows replacement with retained ownership

- **WHEN** the project or recovery owner publishes staged bytes to a verified existing target
- **THEN** it keeps the required ownership checks through replacement and only records success after publication
- **AND** a failed replacement does not delete the previous file or an identified foreign staging file
