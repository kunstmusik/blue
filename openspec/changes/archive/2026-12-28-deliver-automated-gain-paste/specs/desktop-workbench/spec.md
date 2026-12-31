## ADDED Requirements

### Requirement: Deliver a qualified pasted gain at the current Score time

During ordinary Score playback the desktop SHALL use the original paste and its most recent qualifying history transition to deliver an eligible single automated gain on an unchanged empty-start processor graph. It SHALL keep automated and manual control authority separate and require confirmed adoption before treating the new owner as sounding.

#### Scenario: Paste and revisit the same gain

- **WHEN** the composer pastes a qualified enabled gain with a linear automation curve in Master Post during ordinary Score playback
- **THEN** the gain follows elapsed Score time on the same playback pass
- **AND** Undo restores the dry signal and Redo restores the gain at the later playback time

#### Scenario: Another publication cannot stand in for the gesture

- **WHEN** a stale, unrelated or incompatible edit would introduce an unconfirmed automated gain
- **THEN** the desktop keeps the new owner out of the sounding graph and grants it no manual writer
- **AND** an uncertain delivery follows the existing session retirement policy

#### Scenario: Undo restores a confirmed owner after an incompatible edit

- **WHEN** the composer restores the same gain after a deferred change, including with an independently muted strip
- **THEN** the desktop checks the actual running owner before allowing a switch to reopen
- **AND** the restoration cannot recreate a failed insertion or borrow another paste’s authority
