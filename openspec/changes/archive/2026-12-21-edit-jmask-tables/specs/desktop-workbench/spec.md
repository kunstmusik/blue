## ADDED Requirements

### Requirement: JMask table graph editing

The JMask editor SHALL let the composer preview and edit points in the selected table alongside numeric fields, with transactional publication through project history.

#### Scenario: Graph gesture

- **WHEN** the composer drags a point in a JMask table and releases in its owning edit scope
- **THEN** the desktop publishes one final position as an undoable edit and preserves endpoint times and point order

#### Scenario: Cancelled or stale gesture

- **WHEN** the composer cancels a graph gesture or its owning edit scope changes
- **THEN** the gesture contributes no authored edit, while prior draft changes remain available
