## ADDED Requirements

### Requirement: Select Score objects by row and beat

The blank Score and Track menus SHALL replace object selection in active container order using the context row or beat, without editing authored data.

#### Scenario: Layer selection

- **WHEN** Select Layer targets a Track containing clips and ordinary entries
- **THEN** only that row’s selectable items are returned in their stored order with correct editor targets

#### Scenario: Inclusive boundaries

- **WHEN** the chosen beat is 4 and objects span [1,4], [3,5] and [4,6]
- **THEN** Before includes only the first and After only the third across eligible rows, using end ≤ 4 and start ≥ 4 respectively

#### Scenario: Empty nested view

- **WHEN** a valid boundary command has no matches in a nested view
- **THEN** the object selection clears without selecting root objects

#### Scenario: Stale menu

- **WHEN** navigation or a rejected draft invalidates an open menu
- **THEN** the command leaves selection, history and playback unchanged

#### Scenario: Equal Track starts

- **WHEN** an authored clip, object and second clip all start at the context beat
- **THEN** Select Layer and Select All After both retain clip/object/clip order and their distinct editor targets
