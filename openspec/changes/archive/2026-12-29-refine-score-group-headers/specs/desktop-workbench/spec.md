## MODIFIED Requirements

### Requirement: Score layer headers

Headers SHALL present the layer name, color, M and S in Electron order. The timeline SHALL share authored row heights with the headers, keep controls aligned at app zoom and let the user rename, recolor and resize supported layers. Unsupported automation and processor controls MAY be omitted.

#### Scenario: Height preview

- **WHEN** the composer drags a resizable layer edge
- **THEN** its header and content resize together and a valid release commits once while interruption restores the previous height

#### Scenario: Color and name

- **WHEN** a composer edits a layer name and color
- **THEN** existing phrase colors remain intact and a new phrase inherits the new color

#### Scenario: Rename a Sound group from its heading

- **WHEN** a composer views visible Sound group headings, including unnamed or identically named groups
- **THEN** show the authored name alone or a readable fallback in muted text on a dark heading with ordinary Score canvas opposite
- **AND** double-clicking the editable label reveals that exact group's name field in Score Manager, even after scrolling
- **AND** Escape cancels while Enter accepts a valid change as one undoable rename

#### Scenario: Reach the correct group processors

- **WHEN** a Sound or Pattern group heading is visible
- **THEN** place its independent N beside the name and keep the button reachable with long names at app zoom
- **AND** preserve Track behavior and never use a root group as a nested editing target
- **AND** when a lone default Sound group heading is hidden, keep its group processor command in Root

### Requirement: Direct layer creation from the Score

The Score SHALL offer a double-click target beneath each editable top-level group to append a layer in that group.

#### Scenario: Append in place

- **WHEN** a composer double-clicks the spacer below one editable group
- **THEN** one new layer appears in that group and a single Undo restores the original layout

#### Scenario: Edit a chain

- **WHEN** a composer activates a note processor control
- **THEN** the editor targets the requested layer or group without adding a layer

#### Scenario: Hover a compact append spacer

- **WHEN** a composer hovers an editable header spacer
- **THEN** reveal only a centered plus on the unchanged dark background
- **AND** align both spacer columns at 20 logical units across zoom levels and scrolling
- **AND** keep the group context menu on the header side and blank Score selection on the canvas side

### Requirement: Recognizable compact workbench controls

The desktop SHALL separate inactive dock tabs and expose control state without using an idle focus outline.

#### Scenario: Dock tabs at rest and on hover

- **WHEN** a user scans and hovers adjacent dock tabs
- **THEN** show single dividers between inactive neighbors, preserve the selected tab edge and fit the compact close mark without shifting the label or neighboring tabs

#### Scenario: Check chain and keyboard routing

- **WHEN** a visible group or layer header offers note processor editing
- **THEN** show a quiet N control for an empty chain matching the other layer actions and distinguish a populated chain with a visible mark
- **AND** expose Virtual Keyboard routing as a dropdown with Focused Target and Direct Channel, identifying the selected mode
