## ADDED Requirements

### Requirement: Preserve explicit Java BSB envelope traversal

The shared BSB loader SHALL retain explicit version 2 linePoint traversal in source order and diagnose descending x at its owning line. The diagnostic MUST explain that TypeScript cannot reopen the envelope until corrected. Ordinary unordered Score and Zak lines MUST remain errors.

#### Scenario: Descending segment

- **WHEN** a Java BSB widget contains an explicitly encoded descending segment
- **THEN** the typed points and signed relative displacement survive canonical reload with a warning and without sorting or clamping.

#### Scenario: Invalid mixed format

- **WHEN** a widget also carries compact legacy points
- **THEN** the load fails atomically.
