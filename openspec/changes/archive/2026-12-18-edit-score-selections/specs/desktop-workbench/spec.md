## ADDED Requirements

### Requirement: Multi-phrase score interaction

The score SHALL render selected phrases in the Electron style, support Shift toggles and marquee selection, and offer group movement and clipboard actions without stealing text input shortcuts.

#### Scenario: Add and move

- **WHEN** the composer adds a second phrase to a selection and drags either selected body
- **THEN** both preview with a common offset and a valid release publishes one operation

#### Scenario: Interrupted gesture

- **WHEN** a selection gesture is cancelled or becomes stale
- **THEN** transient geometry is discarded without committing changes to the document
