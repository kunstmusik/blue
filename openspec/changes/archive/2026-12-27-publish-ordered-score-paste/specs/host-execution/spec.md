## ADDED Requirements

### Requirement: Atomic ordered mixed paste during ordinary Score playback

For an eligible ordered Score chain the host SHALL publish a committed group of qualified unbound processors and a manual Send as one complete audible revision. It SHALL preserve retained owners and execute Master last.

#### Scenario: Paste between an occupied source trim and Send

- **WHEN** a single project command inserts a delay, a Send and a trim in that order after the saved trim on source Pre or Post
- **THEN** both new processors and the new route enter the same block with their normal transitions and no intermediate audible revision
- **AND** the copied Send reads before the copied trim, the saved Send reads after it and the original Master delay continues without retriggering the Score

#### Scenario: Undo and restore a settled group

- **WHEN** the composer undoes a settled paste and redoes it after retirement
- **THEN** each action changes the complete group in one audible revision while retained processing continues through the transitions
- **AND** Redo restores the authored identities with fresh processing memory and a fresh Send incarnation

#### Scenario: Prevent partial adoption

- **WHEN** the ordered proposal is declined because a member cannot be installed
- **THEN** neither a processor subset nor the new Send is published, the authored change remains undoable and unrelated queued edits cannot silently apply the refused group
- **AND** a stale reply, gate-only update or retained rack cannot confirm the group
