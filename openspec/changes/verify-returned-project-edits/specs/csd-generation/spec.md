## ADDED Requirements

### Requirement: Return edits on reviewed desktop projects

A compatibility study SHALL identify the exact original, verify sequential edits and reopened data, and classify each execution boundary as passed, failed, rejected or unrun. No new execution authorization follows from successful loading.

#### Scenario: Compare an exchanged study

- **WHEN** both implementations have saved a reviewed study
- **THEN** reopen it and verify its edits, unchanged references and generation results before interpreting measured audio

#### Scenario: Reject drift before audio

- **WHEN** an input no longer matches its reviewed digest
- **THEN** refuse the comparison without executing a script or starting an unreviewed render
