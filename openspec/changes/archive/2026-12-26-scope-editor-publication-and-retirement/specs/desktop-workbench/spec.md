## ADDED Requirements

### Requirement: Local Track publication and project command ownership

The desktop SHALL keep unrelated drafts intact when a Track editor closes. It SHALL provide actionable feedback or carry out a requested Score action after settling valid text and SHALL retire work at most once across competing shutdown paths.

#### Scenario: Two drafts

- **WHEN** a user applies one closing Track window while another draft is unfinished
- **THEN** one project history entry includes only the closing Track and the other text remains editable

#### Scenario: Superseded prompt

- **WHEN** the owner, revision or editor changes
- **THEN** a late reply cannot publish or discard a replacement

#### Scenario: Competing close

- **WHEN** workbench, root and window retirement overlap
- **THEN** live services and child windows are released safely even if only weak owners remain
