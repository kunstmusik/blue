## ADDED Requirements

### Requirement: Score layer headers

Headers SHALL present the layer name, color, M and S in Electron order. The timeline SHALL share authored row heights with the headers, keep controls aligned at app zoom and let the user rename, recolor and resize supported layers. Unsupported automation and processor controls MAY be omitted.

#### Scenario: Height preview

- **WHEN** the composer drags a resizable layer edge
- **THEN** its header and content resize together and a valid release commits once while interruption restores the previous height

#### Scenario: Color and name

- **WHEN** a composer edits a layer name and color
- **THEN** existing phrase colors remain intact and a new phrase inherits the new color
