## ADDED Requirements

### Requirement: Protect desktop dialog drafts

The desktop SHALL ignore backdrop clicks on shared modal dialogs by default. An explicit outside-dismiss opt-in MAY be used for transient choosers. Changed Mixer effect definitions, tempo and time signature maps, Note Processor chains and code, and Missing Audio replacement choices SHALL require confirmation before intentional dismissal by Escape, Cancel or an available close control. Clean drafts and simple decisions SHALL retain direct explicit dismissal.

#### Scenario: Preserve unsaved work

- **WHEN** the user clicks outside a changed editor or its confirmation
- **THEN** the draft and the active dialog remain open and no project action occurs

#### Scenario: Dismiss only the requested draft

- **WHEN** a user cancels a changed nested code editor
- **THEN** Keep Editing is the initial safe choice, Escape returns to editing and Discard Changes closes only that code editor without changing the chain or history

#### Scenario: Retire pending work

- **WHEN** a draft is retired or a pending Missing Audio validation completes after a cancellation request
- **THEN** stale decisions and work cannot publish, dismiss a replacement editor or change project history
