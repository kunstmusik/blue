## ADDED Requirements

### Requirement: Arrange selected Track clips and objects

The timeline SHALL offer the applicable Track arrangement commands on either selected entry kind. It SHALL preserve the full selection and issue a single validated command for the captured targets.

#### Scenario: Arrange from either selected entry

- **WHEN** a composer opens the context menu on a selected Track AudioClip or SoundObject in a mixed Track selection
- **THEN** both offer Follow the Leader, Reverse, Align Left, Align Center, Align Right and Shift
- **AND** clip-incompatible commands including objective measurement and grouping cannot edit a subset

#### Scenario: Cancel or supersede Shift

- **WHEN** a Shift dialog is cancelled or its owning frame, revision, document or selection has changed before confirmation
- **THEN** the captured edit publishes nothing and cannot retarget another entry

#### Scenario: Select incompatible surfaces

- **WHEN** a selection spans Score and Track surfaces
- **THEN** arrangement commands are unavailable for the combined selection and cannot transform only the matching entries

#### Scenario: Preserve the inspector and effective timeline

- **WHEN** a Track transform invoked on one clip is undone after inspecting another clip
- **THEN** the prior inspector is restored and changing the inspected clip during a pending Shift gesture prevents a stale selection
- **AND** an applicable Global Score tempo edit and its undo or redo refresh displayed playback spans, waveform and fade geometry without changing authored positions or ruler snapping
