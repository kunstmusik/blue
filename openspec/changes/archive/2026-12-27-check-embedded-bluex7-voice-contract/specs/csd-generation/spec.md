## ADDED Requirements

### Requirement: Embedded BlueX7 voice contract

The embedded BlueX7 voice used for project generation SHALL retain its reviewed parameter order, live adaptation, pitch envelope references, release and output semantics.

#### Scenario: Adapt a voice

- **WHEN** the project compiler inlines the embedded voice for a selected algorithm
- **THEN** the selected algorithm and fallback remain, live envelope reads use the expected arrays, and release and instrument output occur in order

#### Scenario: Drift in the asset contract

- **WHEN** a required signature field, marker or substitution target disappears or changes order
- **THEN** a regression check fails without weakening the asset digest or TypeScript comparisons
