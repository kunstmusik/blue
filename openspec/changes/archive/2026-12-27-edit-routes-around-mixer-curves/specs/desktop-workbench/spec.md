## ADDED Requirements

### Requirement: Edit parallel Mixer routes around confirmed Score curves

During an ordinary Score the workbench SHALL allow compatible parallel Mixer routing edits around confirmed dynamic automation without restarting playback. Pending, failed, moved or jointly edited curves SHALL NOT acquire a writer through a routing update.

#### Scenario: Edit around a sounding lane

- **WHEN** a user adds an independent path, adjusts its level, undoes and redoes the edit, then changes and releases an existing curve
- **THEN** one playback run retains the curve until release and audibly follows each acknowledged change

#### Scenario: Unconfirmed or changed site

- **WHEN** an edit requires an unconfirmed curve or changes an automated attachment
- **THEN** the authored edit remains undoable and the previous healthy audio continues with a visible deferral
