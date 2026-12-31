## ADDED Requirements

### Requirement: Reloadable discrete piano fields

The XML reader SHALL round discrete piano note values to nearest with half ties toward positive infinity and validate the resulting number against the field bounds before publishing a project.

#### Scenario: A default cannot be materialized safely

- **WHEN** a field has range [0, 0.75], a default of 0.75 and every existing note explicitly specifies 0
- **THEN** loading and saving are permitted and creating a note that would materialize 1 fails atomically
- **AND** loading a note that omits this field or supplies 0.75 fails with a diagnostic at the affected note or field

#### Scenario: A number immediately below a half tie

- **WHEN** a discrete field in range [0, 1] supplies 0.49999999999999994 as its value or inherited default
- **THEN** the canonical note stores 0 and can be read back unchanged
