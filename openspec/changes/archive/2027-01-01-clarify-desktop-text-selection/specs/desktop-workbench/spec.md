## ADDED Requirements

### Requirement: Visible desktop text selection

The Rust desktop SHALL use an opaque Cobalt (#3870C5) fill and white text for selected text in ordinary fields, multiline text, syntax editors and Output. Selecting text SHALL preserve the contents, copying, focus behavior and all non-text selection colors.

#### Scenario: Select part of a field

- **WHEN** the composer selects part or all of Default Author
- **THEN** the selected characters have at least 4.5:1 contrast with the fill and the fill has at least 3:1 contrast with the field
- **AND** clearing the selection restores the ordinary field appearance

#### Scenario: Select source and output

- **WHEN** a selection spans syntax colors or part of an Output message
- **THEN** the selected characters share the field selection colors
- **AND** unselected content keeps its existing syntax or message styling

#### Scenario: A second window closes during field creation

- **WHEN** Blue creates an input in a surviving window during the same update that closes another window
- **THEN** the focused input shows white selected text on Cobalt
- **AND** focusing a new Csound editor still triggers opcode lookup
