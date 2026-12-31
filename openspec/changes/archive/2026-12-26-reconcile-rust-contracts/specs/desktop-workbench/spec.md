## MODIFIED Requirements

### Requirement: Compatible live manual controls

Editing a control SHALL NOT stop a healthy pass. Loss of trusted state SHALL retire the affected pass under the playback retirement requirement. Values bound to the running pass MUST act on the intended parameter. A completed gesture MUST use one project history entry. Preview, cancellation, failed delivery and readback MUST preserve canonical state and keep automation owners protected.

#### Scenario: Edit one bound control during Play

- **WHEN** a user adjusts a bound fader, pan control, Send amount or supported numeric instrument or effect control
- **THEN** the corresponding sounding value changes independently of other owners. Undo and redo reconcile the same binding while the run and edit remain compatible

#### Scenario: Respect owner update timing

- **WHEN** a numeric control of an enabled instrument or effect changes while a note is held
- **THEN** the value is written to the running pass, whatever code reads it. A control-rate reader changes at once. An init-rate reader keeps the held voice's value and takes the edit on the next note, without a notice

#### Scenario: Cancel a delivered preview

- **WHEN** a user cancels after a preview reached a sounding engine
- **THEN** the active binding returns to the committed value and no history entry is created. An unconfirmed restoration blocks competing writes and is shown as requiring recovery. A matching value alone cannot confirm restoration while an earlier preview might still apply

#### Scenario: Continue metering and repeat confirmed values

- **WHEN** a bound compatible value or gate changes through commit, undo or redo during metered loop playback
- **THEN** the same pass keeps its meter attribution. A verified repeat starts with the latest confirmed compatible state and fresh pass readings, leaving deferred values for the next Play

#### Scenario: Enforce ownership and expose delivery failure

- **WHEN** automation owns the target, the binding has retired or the engine declines a write
- **THEN** obsolete traffic cannot affect another run or owner. An automated value refuses a competing manual edit. An unapplied committed value stays in the project, a healthy pass continues and a notice shows the difference

#### Scenario: Value compiled into the pass

- **WHEN** a user edits a text, file or line control, or recalls a preset that changes one, during playback
- **THEN** playback continues, live values in the same edit are heard and a notice says that the rest is heard on the next Play

#### Scenario: Switch an effect or Send

- **WHEN** a user enables or bypasses an effect or a Send during playback with a mixer and a writer, including by undo or redo
- **THEN** held notes are heard with and without it at once, including one that was off when Play started

#### Scenario: An effect that is off does nothing

- **WHEN** Play starts with an effect that is off and the user never enables it
- **THEN** it initializes nothing: no file is opened, no command runs, no table is made and the output is unaffected

#### Scenario: An effect that is off cannot be compiled

- **WHEN** an effect that is off has code that would keep the pass from being compiled
- **THEN** Play starts without its code and enabling it is deferred with the notice

#### Scenario: An effect that is off cannot start

- **WHEN** a user enables an effect that was off at Play and it fails to initialize
- **THEN** playback and looping continue with the dry signal, a message says that it stays bypassed until the next Play and a completed pass is not reported as failed

#### Scenario: An effect that must not initialize twice

- **WHEN** an effect that is off uses a command, scheduling, evaluation, device or file-appending opcode listed in the design
- **THEN** enabling it during playback is deferred with the notice

#### Scenario: Toggle without a live path

- **WHEN** a user changes the mixer enable, a panning setting, an instrument enable or the mute or solo of a layer that is not an audio track
- **THEN** playback continues and a notice says that the change is heard on the next Play

#### Scenario: Deferred edit before a later one

- **WHEN** a deferred edit is followed by a value, mute, automation or note edit that the pass can take
- **THEN** the later edit is heard

#### Scenario: Engine is lost

- **WHEN** the engine crashes, disconnects or cannot confirm a write
- **THEN** playback ends with a notice and the project keeps the edit

### Requirement: Shared library exchange and recovery checks

Blue SHALL preserve the shared Electron SQLite contract across supported resource edits and XML exchange and refuse recovery during active use.

#### Scenario: Concurrent users

- **WHEN** an Electron peer or the native GPUI library client is writing a library
- **THEN** another client cannot reset the underlying store and a stale save cannot discard the write

#### Scenario: Exchange

- **WHEN** a user exports supported resources through either client
- **THEN** the equivalent XML contains the same payloads and can be read by the other client

### Requirement: Live controls during Clips playback

Compatible instrument and mixer controls SHALL act on a healthy Clips performance without ending it. Loss of trusted state MUST retire that performance without discarding the edit.

#### Scenario: Turn a knob on a looping clip

- **WHEN** a user turns an instrument knob or a fader while a clip loops
- **THEN** the change is heard, and undo and redo are heard the same way

#### Scenario: Launch after an edit

- **WHEN** another clip or scene is launched after a control edit
- **THEN** it starts with the edited value

#### Scenario: Undeliverable value

- **WHEN** a control edit cannot reach an otherwise healthy session
- **THEN** playback continues, the edit is saved and a notice says that it is heard on the next Play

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
- **THEN** the affected pass stops with a notice to play again. A committed edit stays in history and a preview cannot become a durable edit through failure

### Requirement: Live BlueX7 editing

Editing BlueX7 voice values during a compatible performance SHALL be heard without restarting playback.

#### Scenario: Sounding and later notes

- **WHEN** a voice value changes during playback
- **THEN** output level, feedback, modulation depth and operator enables affect sounding notes and the other values affect the next note

#### Scenario: Repeated edits on one held note

- **WHEN** output level, feedback, modulation depth or an operator enable changes several times while a note is held
- **THEN** each change is heard relative to the one before it and lasts until the next change

#### Scenario: Whole voice

- **WHEN** the author imports or resets a compatible enabled voice during playback without replacing custom post-processing code
- **THEN** the complete voice reaches the engine as one change

#### Scenario: Automated control

- **WHEN** automation owns a BlueX7 control
- **THEN** manual editing stays refused and the automation continues

#### Scenario: Text edit

- **WHEN** an edit, reset or import changes BlueX7 post-processing code during playback
- **THEN** a healthy pass continues and a notice explains that the compiled change waits for the next Play
