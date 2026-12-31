## ADDED Requirements

### Requirement: Managed performance input

The engine host SHALL negotiate input for the installed project and track voice ownership through terminal receipts.

#### Scenario: Independent notes

- **WHEN** one of two held notes is released
- **THEN** only the addressed voice retires

#### Scenario: Panic

- **WHEN** the client cancels all managed input
- **THEN** authored Score audio can continue independently
