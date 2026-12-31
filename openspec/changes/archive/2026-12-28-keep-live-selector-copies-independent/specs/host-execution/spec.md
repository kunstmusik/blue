## ADDED Requirements

### Requirement: Keep live selector copies independent across placement changes

An eligible running stereo Score SHALL keep the gain and selector of each of two supported processor instances bound to that instance across duplicate, move, edit and history operations.

#### Scenario: Change the earlier of two copies

- **WHEN** the user changes the earlier processor and then moves it after the other processor
- **THEN** the later output initially stays unchanged and the move exposes the edited value
- **AND** Undo and Redo preserve both processors' bindings and the held note

#### Scenario: Reject a bad destination before publication

- **WHEN** a combined numeric and selector update names a stale, duplicate, inactive or unsupported destination, exceeds the control budget, or fails during staging
- **THEN** the host does not publish a partial revision and follows the cancellation and uncertain delivery rules

#### Scenario: A legacy Master Send follows a selector

- **WHEN** project history restores an unsupported Send on either Master chain while a selector remains installed
- **THEN** the user can mute the confirmed graph but cannot reopen it using the incompatible placement as evidence
- **AND** a disabled Send is subject to the same check
