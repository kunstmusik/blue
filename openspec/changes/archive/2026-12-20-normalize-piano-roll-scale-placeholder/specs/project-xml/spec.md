## ADDED Requirements

### Requirement: Recover historical PianoRoll scale placeholders

The PianoRoll loader SHALL recognize exactly two scale elements when the first has no attributes, child elements or non-whitespace text and the second contains child elements. It MUST report warning `SL-H10` at the first path, validate the second normally and save only the resulting scale. This rule SHALL apply to embedded and standalone PianoRoll objects independently of project version.

#### Scenario: Recover a stored tuning

- **WHEN** the first scale is a historical placeholder and the second holds a valid tuning
- **THEN** the canonical save retains the populated tuning once and reopens unchanged without the placeholder warning

#### Scenario: Conflicting scales

- **WHEN** the first scale contains data, the second has no children or there are more than two scales
- **THEN** duplicate scales fail with a cardinality diagnostic at the second scale and leave any published document unchanged

#### Scenario: Invalid tuning after a placeholder

- **WHEN** the populated scale fails validation after a recognized placeholder
- **THEN** the first warning and the validation error retain their original indexed paths and no partial result is published
