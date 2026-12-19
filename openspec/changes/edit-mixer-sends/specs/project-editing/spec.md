## ADDED Requirements

### Requirement: Independent project sends

The document SHALL support creation, retargeting, manual level editing, cross-strip moves, duplication and copying of sends with the same routing checks as outputs. A send amount SHALL be finite and linear from zero to one.

#### Scenario: Insert and move

- **WHEN** the user adds a send to an eligible chain and moves it to another eligible strip and tap
- **THEN** the new send starts enabled at unity. The move retains the entry, amount parameter, mode, curve and destination. Undo restores the original owner, slot and gates

#### Scenario: Copy and rename

- **WHEN** a copied send’s destination is renamed before paste
- **THEN** paste follows that return’s identity. The copy gets fresh entry and parameter IDs, the authored amount as its manual value and the original curve with automation disabled. It remains undoable even with curve points

#### Scenario: Refuse an unsafe copy or edit

- **WHEN** a copied return was deleted and replaced under the same name, a paste would close a cycle, or a manual write would compete with automation
- **THEN** the project, clipboard, selection and undo history remain unchanged
