## ADDED Requirements

### Requirement: Position-aware internal Mixer moves

The desktop Mixer SHALL move an existing effect or Send by stable entry identity within or between compatible strips and taps, by pointer and keyboard. It SHALL preserve controls, automation and the owning editor. A committed move SHALL be one reversible project action, selecting and revealing the entry in its destination chain.

#### Scenario: Drop before or after a row

- **WHEN** the composer drags an existing entry over either half of a row, including a Send
- **THEN** an insertion indicator identifies the slot and release moves the same entry there, adjusting for same-chain removal exactly once. Dropping on unoccupied chain space appends, including in an empty chain

#### Scenario: Choose an exact position without dragging

- **WHEN** the composer invokes Move Effect or Move Send by menu or Alt+M
- **THEN** the desktop offers chain and position choices with unavailable Send destinations explained. Push commands and Alt+Arrow remain available. A successful move focuses the destination and Undo and Redo preserve the entry identity

#### Scenario: Refuse a stale or unsafe move

- **WHEN** the composer cancels, drops adjacent to the unchanged position, leaves the owning frame, changes the document or revision, targets another project or requests a forbidden route
- **THEN** no move or fallback copy occurs. Existing drafts and history remain available and a rejected route cannot detach the source

#### Scenario: Keep library transfers independent

- **WHEN** the composer drops a library effect into a chain or transfers a project effect to the library
- **THEN** the transfer remains an independent copy and does not move a project entry
