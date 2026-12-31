## ADDED Requirements

### Requirement: Distinguish saved effect owners with matching local widget IDs

The live control plan SHALL resolve a manual control within its effect owner after project reload even when a different effect has the same name and local widget ID.

#### Scenario: Edit two reloaded controls independently

- **WHEN** a project stores two qualified gains with matching local widget IDs and distinct parameters
- **THEN** their live channels differ and each preview requires its own owner and parameter
- **AND** each committed edit and Undo targets only the corresponding channel
