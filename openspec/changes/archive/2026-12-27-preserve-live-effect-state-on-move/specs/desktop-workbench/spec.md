## ADDED Requirements

### Requirement: Reorder a ringing effect during Score playback

Blue SHALL keep a qualified stateful stereo Master Post effect sounding through a move and its Undo and Redo during an ordinary Score performance. A rejected live order MUST leave the confirmed processors intact. A late result MUST NOT affect another run.

#### Scenario: Move while echoes remain

- **WHEN** a composer uses a Mixer move command on a ringing delay next to a gain
- **THEN** its tail follows the new path once at the first ready processing boundary without restarting the delay, transport or sustained notes
- **AND** one history action preserves the selected identity, controls and bindings
- **AND** each discontinuous move, Undo or Redo receives one sample-linear 10 ms Master correction without reprocessing the old route

#### Scenario: Return to the saved order

- **WHEN** a composer undoes to the saved order and redoes the move during playback
- **THEN** the history and dirty state follow each gesture while the processors retain their evolving audio state
- **AND** a fresh playback after saving and reopening starts with the saved order and fresh processor state

#### Scenario: Race a refused move with a newer request

- **WHEN** the session refuses an order or loses the acknowledgement while the composer undoes or stops playback
- **THEN** the project keeps its latest authored state and Blue reconciles the actual audible order before further publication
- **AND** a stale result cannot advance the new order or consume a later performance
