## ADDED Requirements

### Requirement: Scripted score object editors

The desktop SHALL edit Python, JavaScript and Clojure Score objects through history without implicitly starting an interpreter.

#### Scenario: Edit a script

- **WHEN** a user changes code or its process-on-load flag and applies the edit
- **THEN** preserve other placements and recover the previous source and flag on undo

#### Scenario: Open existing Clojure

- **WHEN** a Clojure placement is selected without an execution host
- **THEN** display and allow editing the retained code without requiring a Java process
