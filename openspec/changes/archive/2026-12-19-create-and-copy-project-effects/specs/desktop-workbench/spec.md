## ADDED Requirements

### Requirement: Project effect construction and transfer

The mixer SHALL offer New Effect, Duplicate, Copy, Cut and Paste on eligible chains. The owning project’s clipboard SHALL contain a detached snapshot and survive changes of focus within that project.

#### Scenario: Create on an empty chain

- **WHEN** the user opens New Effect in Bus Pre, edits the interface and confirms
- **THEN** one complete instance is appended and selected in Bus Pre. Cancel and stale approval create no placeholder, history entry or window

#### Scenario: Transfer to another chain

- **WHEN** the user copies an effect and pastes repeatedly in another strip
- **THEN** Copy leaves history clean. Each paste follows the current selection or appends without one and selects the new copy. Another project cannot consume that private buffer

#### Scenario: Cut an open instance

- **WHEN** the user cuts an effect which has a pending performance edit
- **THEN** the existing draft policy prevents loss. Only a successful removal updates the clipboard and retires its window
