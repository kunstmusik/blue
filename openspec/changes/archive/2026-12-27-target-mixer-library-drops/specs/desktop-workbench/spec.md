## ADDED Requirements

### Requirement: Address Library effect drops by Mixer row boundary

The Mixer SHALL accept a Library effect before or after each entry, including the first, and append over empty chain space. The indicated boundary SHALL determine one independent typed paste regardless of selection. A focused chain SHALL provide keyboard access to before-placement and retain ordinary Paste behavior.

#### Scenario: Drop before the first row

- **WHEN** another entry is selected and a Library effect is dropped on the first row's upper target
- **THEN** a fresh copy takes the first position, receives selection and keyboard focus, and Undo and Redo restore order and identities

#### Scenario: Drop after the last row

- **WHEN** a Library effect is dropped on the last row's lower target
- **THEN** exactly one copy follows that row and prior entries retain their order

#### Scenario: Invalid or competing target

- **WHEN** an addressed transfer has a stale source, row, document, revision or frame
- **THEN** publication fails without appending or consuming redo and an internal processor drag never becomes a paste

#### Scenario: Paste from the row menu

- **WHEN** a composer invokes Paste Library Effect Before from an effect or Send row
- **THEN** the named command shows the platform shortcut and pastes the captured Library effect before that entry only while the same clipboard and selection remain current
- **AND** a changed clipboard leaves the chain and any redo branch intact

## MODIFIED Requirements

### Requirement: Create and transfer effects in an occupied Score chain

During eligible ordinary Score playback the Mixer SHALL preserve the distinct insertion points for New, row drop and Duplicate on occupied Pre and Post chains. Each accepted change SHALL have one history action and one complete audio adoption while unaffected processors retain state.

#### Scenario: Cancel or confirm New on a populated chain

- **WHEN** the composer starts a new effect from a trim preceding a Send and cancels after editing
- **THEN** no project revision, history entry or audio change occurs
- **AND** confirming a qualified delay in a new draft appends it after the Send even when the trim is selected

#### Scenario: Drop on a row and duplicate

- **WHEN** the composer drops a qualified library delay at the midpoint or on the lower half of the trim while the Send is selected and duplicates the dropped effect
- **THEN** the first delay follows the trim and the independent duplicate follows it before the Send
- **AND** each starts with fresh memory while earlier effects and the downstream Master continue processing

#### Scenario: Cut and revisit the chain

- **WHEN** the composer cuts the duplicate and uses Undo and Redo after each change settles
- **THEN** Cut captures the effect and removes only the duplicate, Undo restores authored identities, and restored processors start with fresh memory
- **AND** the original saved chain is clean on return and the edited order survives save and reopen
