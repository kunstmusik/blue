## ADDED Requirements

### Requirement: Launch shared Clips with a saved automated Send

A supported Clips-first shared launch with a single assigned source Send SHALL install the saved curve at its original routing target before launching a voice. Its amount SHALL follow project beats independent of elapsed engine time.

#### Scenario: Reopen and launch

- **WHEN** a composer reopens a supported project, starts a Clip and joins the Score
- **THEN** the first audible block and following breakpoints use the saved curve, the join preserves the clock and the original curve retains exclusive control until released

#### Scenario: Fail closed or replay

- **WHEN** the required owner, capability or confirmed installation is unavailable
- **THEN** the automated launch cannot proceed as a manual mix, late work cannot restore it, and a new launch requires a fresh confirmation
