## ADDED Requirements

### Requirement: Compact Score navigation and management

The Score SHALL remove the inline zoom stepper, combine Root with its disclosure and expose Score Manager through a labeled gear with a hover border.

#### Scenario: Manage the Score

- **WHEN** the pointer enters the gear and activates it
- **THEN** the button shows its hover affordance and opens the existing manager

#### Scenario: Navigate nested objects

- **WHEN** a user opens the path menu
- **THEN** the current path and existing ancestor actions remain accessible
