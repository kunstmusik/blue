## ADDED Requirements

### Requirement: Mixer and instrument control on shared Scores

The desktop SHALL deliver manual mixer and instrument values and mute and solo gates to an eligible shared Scheduled or Track audio Score in committed order, with the same preview, undo and failure behavior as ordinary playback.

#### Scenario: Fader and gate edits

- **WHEN** the user changes a level, pan, instrument knob, mute or solo during shared playback
- **THEN** the change is heard without restarting playback and undo and redo are heard the same way

#### Scenario: Cancelled preview

- **WHEN** the user cancels a drag during shared playback
- **THEN** the committed value sounds again

#### Scenario: Note move after a control edit

- **WHEN** a note is moved after a level, knob or gate changed in the same shared pass
- **THEN** the move is published and the changed level or gate keeps sounding

#### Scenario: Edit while paused

- **WHEN** the user changes a control while the shared Score is paused
- **THEN** the committed value sounds after Resume

#### Scenario: Unsupported project

- **WHEN** a Score has automation, private controls, looping, a mixer outside the shared profile or a Track audio mixer that accepts live effect inserts and routing
- **THEN** playback keeps the ordinary writer and its existing live edits

#### Scenario: Unconfirmed write

- **WHEN** the engine cannot confirm a control or gate write
- **THEN** playback stops with a notice to play again and the project is unchanged

## MODIFIED Requirements

### Requirement: Mixer meters for each playback writer

The workbench SHALL show run-scoped mixer meters whenever metering is requested. Powered Project Audio and shared Scheduled and Track audio Scores SHALL read them from their shared session. Every other metered Score SHALL keep the ordinary meter windows.

#### Scenario: Metered Score uses the writer that owns its mixer

- **WHEN** the user enables meters and plays a Score whose mixer gates require the ordinary writer
- **THEN** playback uses the ordinary writer with its own meter layout and the Mixer panel shows readings for the active pass

#### Scenario: Metered powered Project Audio

- **WHEN** Project Audio is powered with meters enabled
- **THEN** the shared session supplies the readings without the ordinary meter manifest

#### Scenario: Project Audio edit keeps meters

- **WHEN** a Blue Live or MIDI Input edit advances the document of a running powered session without changing its mixer
- **THEN** the Mixer panel keeps showing that session's readings

#### Scenario: Stop, Park and replay

- **WHEN** a session stops rendering through Stop, Park, completion or teardown
- **THEN** meters clear to Idle, a later Play binds a new pass, and no reading from the retired pass reappears

#### Scenario: Powered session after a Score

- **WHEN** a Score parks or completes while Project Audio stays powered
- **THEN** meters stay active for the live render under a new pass that shows no reading from the Score

#### Scenario: Live Orchestra has no mixer meters

- **WHEN** a Scheduled session admits a live Orchestra, which requires the mixer to be disabled
- **THEN** no meter layout is configured and the metering request does not prevent instrument replacement

#### Scenario: Engine publishes no meter frame

- **WHEN** the running engine publishes no meter frame for the session
- **THEN** the panel reports metering unavailable, presents no fabricated samples and playback continues

#### Scenario: Metered shared Score

- **WHEN** the user enables meters and plays an eligible Scheduled or Track audio Score with an enabled mixer
- **THEN** the shared session plays it and supplies the readings for the active pass

### Requirement: Routed Send amount preview

On a routed live mixer session, dragging a Send amount SHALL be heard before commit through `MIXER_ROUTING_CONTROL`, while gates and Send toggles remain ordering barriers for routing revisions.

#### Scenario: Preview then commit

- **WHEN** a Send amount is previewed and then committed
- **THEN** preview control writes precede the committed routing revision and the committed graph carries the final amount

#### Scenario: Preview cannot overtake a barrier

- **WHEN** a mute or Send toggle is queued or unconfirmed
- **THEN** no preview control write is delivered until that barrier is confirmed

#### Scenario: Refused preview

- **WHEN** the engine refuses any preview control write, including one after earlier writes of the same gesture were accepted
- **THEN** the preview ends with a notice, history is unchanged and every previewed Send returns to its committed amount

#### Scenario: Refused restore

- **WHEN** the engine keeps refusing to restore a previewed Send
- **THEN** Blue stops retrying after a fixed limit and tells the user that the sounding amount can differ until the next Play

#### Scenario: Superseded revision

- **WHEN** the engine applies a routing revision that a newer edit has already superseded
- **THEN** later previews and restores start from the amounts of the applied revision

#### Scenario: First drag after Play

- **WHEN** the user drags a routed Send as the first mixer action of a pass
- **THEN** the preview is heard without an earlier mixer commit, also after an edit made while the engine was starting
