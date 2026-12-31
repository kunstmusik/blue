## ADDED Requirements

### Requirement: Mixer panel and insert selection

The workbench SHALL expose an editable project’s mixer through the Window menu and Shift+F5, using the real channel and insert order.

#### Scenario: Inspect mixer inserts

- **WHEN** the user reveals Mixer and selects either Gain in a channel
- **THEN** the selected slot, side of the fader and available commands identify that instance even after replay

#### Scenario: Protect pending state

- **WHEN** a menu or removal confirmation no longer belongs to the active revision and frame
- **THEN** the stale command makes no edit
