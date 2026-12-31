## ADDED Requirements

### Requirement: Dependent ordered Score edits after removal of an unavailable insert

The managed Score session SHALL keep a cross-strip processor move and a subsequent two-effect paste pending while their locally unavailable insertion anchor remains authored. It SHALL resolve the proven dependency in gesture order after explicit removal of the anchor, without restarting the Score.

#### Scenario: The proposed successor has not reached its new location

- **WHEN** a never-installed processor blocks a move from Subchannel Pre to source Post and two effects are pasted immediately before the waiting mover
- **THEN** the confirmed source, Send, Subchannel and Master continue sounding at their original sites
- **AND** the project retains each separate undoable edit without placing either copy at the old site or publishing a partial group

#### Scenario: Remove the blocker on the same pass

- **WHEN** the composer removes only the unavailable processor and the move and paste still match the original owners and dependent positions
- **THEN** the move is acknowledged before the paste and both copies enter together in one subsequent audible revision with independent memory
- **AND** the existing Send preserves its owner, the Master delay continues last and no synthetic project history steps are added

#### Scenario: Interrupt or refuse the sequence

- **WHEN** a stage is refused, superseded or cancelled, or the pass changes while an acknowledgement is pending
- **THEN** no later stage can use that attempt as authority and a known refusal preserves the last confirmed sound
- **AND** an uncertain adoption retires the affected pass without automatically replaying a mutation

#### Scenario: Revisit the blocker through history

- **WHEN** settled Undo restores the unavailable insert and Redo removes it again
- **THEN** the project revisits the authored identities and dirty states while the unavailable definition remains excluded from audio
- **AND** an already confirmed placement is not installed again and a branched history cannot release abandoned work
