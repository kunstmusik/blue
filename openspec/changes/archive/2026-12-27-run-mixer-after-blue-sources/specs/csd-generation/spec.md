## ADDED Requirements

### Requirement: Run the Mixer after Blue audio producers

For an enabled Mixer the generator SHALL run it after every Blue-managed source of the block, including sparse assignments and generated audio helpers. A suitable named helper MAY be retained when its execution order is already correct. The generator SHALL keep the declaration, startup notes, companions and selected profiles consistent. Authored instrument identities and project XML MUST be preserved.

#### Scenario: A sparse Orchestra

- **WHEN** instrument 2 is the only numeric voice and feeds the Mixer in realtime or disk generation
- **THEN** the Mixer processes that source in the same block, including the first block and the end of the note
- **AND** the generated helper cannot occupy an earlier empty assignment slot

#### Scenario: Live and scheduled helpers

- **WHEN** Blue prepares scheduled playback, a routed companion, or Blue Live
- **THEN** the helper event references the actual final Mixer and address validation cannot mistake an authored instrument for it

#### Scenario: Retain compatible output

- **WHEN** the generator can establish that the named Mixer already runs after all generated producers without depending on optional preprocessor declarations
- **THEN** previously compatible generation stays byte-identical and no silent instruments are added merely to fill numbering holes
