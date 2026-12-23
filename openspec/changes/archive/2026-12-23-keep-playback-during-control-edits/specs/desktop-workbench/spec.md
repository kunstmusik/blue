## MODIFIED Requirements

### Requirement: Compatible live manual controls

While a project plays, editing a control SHALL NOT stop playback for any value, control or playback kind. Values bound to the running pass MUST act on the intended parameter. A completed gesture MUST use one project history entry. Preview, cancellation, failed delivery and readback MUST preserve canonical state and keep automation owners protected.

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
- **THEN** obsolete traffic cannot affect another run or owner. An automated value refuses a competing manual edit. An unapplied committed value stays in the project, playback continues and a notice shows the difference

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

### Requirement: Reconcile committed automation while playing

The desktop SHALL apply compatible committed edits, undo and redo to the sounding automation as one verified update. It MUST preserve playhead and run identity and report rejected, uncertain or deferred delivery with a recovery action. An unconfirmed definition MUST NOT be presented as the audible result.

#### Scenario: Update a curve during a sounding note

- **WHEN** a point or a group of points changes on already installed compatible definitions, including undo and redo
- **THEN** the sounding values follow the accepted definitions on the current playback clock and according to the owner's verified update timing. Held notes keep sounding without a restart or playhead move

#### Scenario: Keep a batch together

- **WHEN** a multi-line edit cannot be applied atomically because a target, payload, budget or required operation is unsupported
- **THEN** no subset is deliberately sent. The committed edit remains available in history and explicit replay applies it in full

#### Scenario: Preserve authority during failure and replacement

- **WHEN** a write is uncertain, Stop or a newer run retires the binding, or a change of ownership is refused
- **THEN** obsolete replies cannot publish or unlock another run, and competing writes remain blocked for a target currently or possibly owned by automation. If delivery is ambiguous, explicit replay starts only after safe retirement of the old run

#### Scenario: Continue metering and repeat confirmed automation

- **WHEN** compatible automation-only commits, undo and redo occur during a metered loop, followed by a verified repeat
- **THEN** readings preserve attribution within the sounding pass. The next pass starts with fresh meter identity and the latest confirmed compatible definitions, leaving deferred edits for explicit replay

#### Scenario: Preserve ownership below the definition threshold

- **WHEN** an enabled curve yields fewer than two authored or projected points
- **THEN** the initial value remains automation-owned even without an installed definition. An edit crossing the definition threshold creates or deletes the definition on the running pass

#### Scenario: Cancel a lane gesture

- **WHEN** a draft drag is cancelled before commit
- **THEN** the audible definition, project revision and history remain unchanged

#### Scenario: Remove automation during playback

- **WHEN** a user removes, disables or undoes automation of a bound control while it sounds
- **THEN** the curve stops, the control's own value sounds and turning the control is heard without restarting

#### Scenario: Add automation during playback

- **WHEN** a user enables or assigns automation of a bound control, or undoes its removal
- **THEN** the curve takes over at the current playback position and the control is locked

### Requirement: Live BlueX7 editing

Editing BlueX7 voice values during a compatible performance SHALL be heard without restarting playback.

#### Scenario: Sounding and later notes

- **WHEN** a voice value changes during playback
- **THEN** output level, feedback, modulation depth and operator enables affect sounding notes and the other values affect the next note

#### Scenario: Repeated edits on one held note

- **WHEN** output level, feedback, modulation depth or an operator enable changes several times while a note is held
- **THEN** each change is heard relative to the one before it and lasts until the next change

#### Scenario: Whole voice

- **WHEN** the author imports or resets a voice during playback
- **THEN** the complete voice reaches the engine as one change

#### Scenario: Automated control

- **WHEN** automation owns a BlueX7 control
- **THEN** manual editing stays refused and the automation continues

#### Scenario: Text edit

- **WHEN** the author changes BlueX7 post-processing code during playback
- **THEN** playback stops with the existing notice
