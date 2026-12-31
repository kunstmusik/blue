## ADDED Requirements

### Requirement: Create and transfer effects in an occupied Score chain

During eligible ordinary Score playback the Mixer SHALL preserve the distinct insertion points for New, row drop and Duplicate on occupied Pre and Post chains. Each accepted change SHALL have one history action and one complete audio adoption while unaffected processors retain state.

#### Scenario: Cancel or confirm New on a populated chain

- **WHEN** the composer starts a new effect from a trim preceding a Send and cancels after editing
- **THEN** no project revision, history entry or audio change occurs
- **AND** confirming a qualified delay in a new draft appends it after the Send even when the trim is selected

#### Scenario: Drop on a row and duplicate

- **WHEN** the composer drops a qualified library delay on the trim while the Send is selected and duplicates the dropped effect
- **THEN** the first delay follows the trim and the independent duplicate follows it before the Send
- **AND** each starts with fresh memory while earlier effects and the downstream Master continue processing

#### Scenario: Cut and revisit the chain

- **WHEN** the composer cuts the duplicate and uses Undo and Redo after each change settles
- **THEN** Cut captures the effect and removes only the duplicate, Undo restores authored identities, and restored processors start with fresh memory
- **AND** the original saved chain is clean on return and the edited order survives save and reopen
