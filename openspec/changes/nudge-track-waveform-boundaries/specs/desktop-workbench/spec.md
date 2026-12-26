## ADDED Requirements

### Requirement: Keyboard movement of source edges

Focused source boundaries SHALL support Left and Right at 10 ms, Shift at 1 ms and Alt or Option at one source frame. Each accepted physical press SHALL produce one reversible range edit.

#### Scenario: Exact frame

- **WHEN** the user presses Option+Right on a focused end at 48 kHz
- **THEN** the end advances one source frame regardless of output rate or zoom and survives reopen

#### Scenario: Competing input

- **WHEN** the event repeats, a text input owns focus, or the selected clip has changed
- **THEN** no stale range or duplicate history entry is published

#### Scenario: At a limit

- **WHEN** the edge cannot advance without crossing the other edge or source extent
- **THEN** the edge remains within its legal range and a no-op preserves redo
