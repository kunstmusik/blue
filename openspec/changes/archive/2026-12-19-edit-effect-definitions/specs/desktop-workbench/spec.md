## ADDED Requirements

### Requirement: Project effect definition dialog

The Mixer SHALL allow a staged definition edit for one project effect with a single history entry on acceptance, preserving other inserts and the local opcode list.

#### Scenario: Commit a full effect edit

- **WHEN** the user changes valid interface, code or definition fields and confirms
- **THEN** the selected insert alone changes and the complete edit can be undone or redone together

#### Scenario: Keep the original on cancellation or conflict

- **WHEN** a draft is cancelled or is no longer bound to the originating project, revision or frame
- **THEN** it cannot replace the project effect
