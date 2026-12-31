## MODIFIED Requirements

### Requirement: Score note processor chains

The desktop SHALL edit ordered Score note processor chains through project history, both in staged dialogs and inline in Score Object Properties for eligible placements.

#### Scenario: Save a chain

- **WHEN** a user edits and reorders processors and saves
- **THEN** use that order on the next generation and make one reversible project edit

#### Scenario: Dismiss or reject

- **WHEN** a user cancels or the captured target is stale or invalid
- **THEN** preserve the committed chain and undo branch

#### Scenario: Inspect a placement

- **WHEN** a composer selects one eligible placement, including a nested placement or Instance
- **THEN** show its own chain or empty state below Repeat Point, or alone if general properties are unavailable
- **AND** omit unsupported chains and recompute eligibility on Machine mode changes

#### Scenario: Edit in Properties

- **WHEN** the composer selects a row or opens the list context menu by pointer or keyboard, including over empty space
- **THEN** provide only ▲ ▼ + − in the toolbar with accessible names, disabled boundaries and every supported family under +
- **AND** offer Copy, Cut, Paste, Clear, Import and Save As… in the context menu with unavailable actions disabled
- **AND** opening menus, selection and copying leave project history unchanged

#### Scenario: Accept an inline change

- **WHEN** the composer accepts a parameter, chain or preset edit
- **THEN** commit one reversible change without changing other scopes or referenced definitions
- **AND** preserve the accepted order across reload and generation
- **AND** reject invalid, composing, cancelled or stale input without publishing partial changes
