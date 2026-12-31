## ADDED Requirements

### Requirement: Code utilities and project consoles

The desktop SHALL offer Csound text utilities, reusable code snippets and project-local consoles that clearly report unavailable interpreters.

#### Scenario: Convert and edit text

- **WHEN** the author converts score table text or edits local Csound options
- **THEN** the original input is preserved on failure and only an explicit save can replace the options file

#### Scenario: Publish snippets

- **WHEN** the author edits a repository entry
- **THEN** its code and tree position persist outside project history, with stale edits rejected

#### Scenario: Project scope

- **WHEN** the user opens a script console
- **THEN** it identifies the selected runtime, refuses unavailable execution and retires any granted session on project replacement
