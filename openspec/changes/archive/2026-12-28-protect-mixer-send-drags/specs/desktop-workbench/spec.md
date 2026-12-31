## ADDED Requirements

### Requirement: Retire interrupted Send moves without publication

The desktop SHALL cancel or refuse a Send move when the gesture is abandoned or its project target is stale.

#### Scenario: Cancel a Send drag

- **WHEN** the composer cancels dragging a Send and then releases the pointer over a legal destination
- **THEN** no move is committed and the original selection and clipboard remain usable

#### Scenario: Revalidate the intended move

- **WHEN** a competing edit changes the source, the destination or the draft that would be displaced
- **THEN** the rejected drop preserves the intervening work and creates no history entry

#### Scenario: Keep chain commands separate from the pointer move

- **WHEN** a Mixer row is being dragged and the focused chain receives a competing keyboard command
- **THEN** the command cannot change that move, the selected entry or the clipboard
- **AND** losing the left button before or after the drag threshold cannot publish a later drop
- **AND** ordinary commands resume once the move ends and unrelated file drags do not suppress Mixer Copy
