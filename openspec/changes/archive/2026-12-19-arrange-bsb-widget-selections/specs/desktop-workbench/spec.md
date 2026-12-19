## ADDED Requirements

### Requirement: BlueSynthBuilder design selection tools

The designer SHALL support multi-selection, clipboard actions, alignment, distribution, grouping and a font chooser.

#### Scenario: Align a selection

- **WHEN** the user selects multiple siblings and aligns or distributes them
- **THEN** the result uses the visible control bounds and produces a single history entry

#### Scenario: Change fonts

- **WHEN** the user picks a family, style and size
- **THEN** the designer previews the choice, applies on confirmation and preserves the original on cancel
