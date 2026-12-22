## ADDED Requirements

### Requirement: Audio-mode Track creation in Score Manager and Clips

The desktop workbench SHALL allow creating Track groups and Track layers in Audio-mode projects from Score Manager and Clips, immediately synchronizing the Timeline, Mixer, and undo/redo history.

#### Scenario: Create Track group and layer from Score Manager in Audio mode

- **WHEN** a composer opens Score Manager on an Audio-mode project and adds a Track Layer Group or adds a Track Layer to an existing Track group
- **THEN** the new Track appears in the Score timeline with `LayerMuteSoloAuthority::Audio` (when the mixer is enabled) and a corresponding strip appears in the Mixer snapshot
- **AND** Undo removes both the Track and its linked Mixer strip and Redo restores both with stable identities

#### Scenario: Create Track layer from Clips in Audio mode

- **WHEN** a composer clicks `Add Track Layer` in Clips on an Audio-mode project
- **THEN** the new Track layer and its linked Mixer channel are created atomically in one history entry
- **AND** Undo and Redo cleanly remove and restore both
