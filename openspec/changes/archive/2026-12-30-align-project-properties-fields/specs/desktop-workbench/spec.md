## MODIFIED Requirements

### Requirement: Project Properties editor

The workbench SHALL open Project Properties in the owning project with access to project metadata, realtime, disk, media and Clojure settings.

#### Scenario: Reveal properties

- **WHEN** a user requests Project Properties
- **THEN** the editor is focused independently of Score Object Properties and other projects

#### Scenario: Invalid input

- **WHEN** a setting fails validation
- **THEN** its draft remains available without partial publication

#### Scenario: Read and edit long fields

- **WHEN** inactive Notes or realtime or disk Advanced Settings contain more lines than fit in a wide or narrow layout
- **THEN** the first line is visible at the top, long lines wrap and excess content stays inside the field
- **AND** entering edit mode retains the full value

#### Scenario: Compare metadata fields

- **WHEN** a project displays single-line Title and Author in wide or narrow layouts
- **THEN** the fields share the same height, insets and text baseline in read-only and editable states, including while editing Author
