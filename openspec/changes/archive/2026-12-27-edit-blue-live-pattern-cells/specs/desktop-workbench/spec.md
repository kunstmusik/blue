## ADDED Requirements

### Requirement: Edit a Blue Live cell in the shared Pattern editor

The desktop SHALL offer the shared Pattern editor for direct PatternObject cells, including disabled cells, without starting playback, changing enablement or granting access to placement-only Test.

#### Scenario: Choose editing independently of performance

- **WHEN** a composer clicks a Pattern cell and uses Enter, Space or Edit Pattern
- **THEN** selection stays in Live Space until the explicit reveal focuses the owning editor frame
- **AND** a double-click still toggles enablement independently

#### Scenario: Leave a row safely

- **WHEN** an unfinished row text composition blocks a switch to another cell
- **THEN** the original editor and draft remain recoverable
- **AND** old callbacks cannot publish after a successful switch

#### Scenario: Hear the next preparation

- **WHEN** a composer finishes a paint stroke and cancels another
- **THEN** the next preparation sees one reversible change and accepted input keeps its original playback

#### Scenario: Trigger while editing a row

- **WHEN** a composer clicks Trigger Selected or Trigger with an edited Live Pattern score still focused
- **THEN** the desktop commits the draft once before preparing the requested batch for the same project and audio run
- **AND** unfinished composition, invalid dimensions or a rejected edit keep their draft and prevent the trigger
- **AND** an equivalent valid dimension such as 04 for four beats allows triggering without a history entry or a change of revision

#### Scenario: Relocate a cell

- **WHEN** an insertion or its undo or redo shifts the inspected cell
- **THEN** the selected Pattern row follows the surviving Live object ID
- **AND** replies bound to the previous location and revision cannot edit the relocated object

#### Scenario: Stop before a focused draft is submitted

- **WHEN** Stop arrives before the deferred trigger can apply its row edit, even with the same powered input available
- **THEN** the pending request neither applies the edit nor submits notes
- **AND** a newer manual trigger supersedes an earlier deferred request
