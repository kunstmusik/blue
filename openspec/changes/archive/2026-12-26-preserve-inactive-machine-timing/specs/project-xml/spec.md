## ADDED Requirements

### Requirement: Inactive Machine timing

An Audio Machine and its historical Sound form MUST retain explicitly unsupported timing and the authored repeat coordinate through migration, standalone transfer and repeated project saves. Inactive score content MUST remain inactive during Audio generation.

#### Scenario: Load inactive timing

- **WHEN** either supported Audio form carries numeric negative one or the named unsupported mode with a repeat point
- **THEN** save the equivalent Audio Machine and repeat coordinate with no change to its Audio events.

#### Scenario: Repeated pattern occurrences

- **WHEN** an Audio Machine with inactive timing and private parameters appears in a pattern
- **THEN** generate the same events, initial control values and independent occurrence channels as its ordinary Audio equivalent.

#### Scenario: Activate score output and undo

- **WHEN** a configuration edit changes such a Machine to Score or Both
- **THEN** use Scale without losing the repeat point. Undo restores the original mode and output. Redo restores the activated configuration.

#### Scenario: Rejected transformation

- **WHEN** the input supplies an unsupported transform on active score output or an invalid configuration is submitted
- **THEN** report the error without replacing the current project, altering the stored timing or advancing history.
