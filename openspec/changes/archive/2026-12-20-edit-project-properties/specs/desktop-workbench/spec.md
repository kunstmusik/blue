## ADDED Requirements

### Requirement: Project Properties editor

The workbench SHALL open Project Properties in the owning project with access to project metadata, realtime, disk, media and Clojure settings.

#### Scenario: Reveal properties

- **WHEN** a user requests Project Properties
- **THEN** the editor is focused independently of Score Object Properties and other projects

#### Scenario: Invalid input

- **WHEN** a setting fails validation
- **THEN** its draft remains available without partial publication
