# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Compatible live manual controls

While an eligible project plays, supported manual controls SHALL act on the intended bound parameter without restarting playback. A completed gesture MUST use one project history entry. Preview, cancellation, failed delivery and readback MUST preserve canonical state and keep automation owners protected.

#### Scenario: Edit one bound control during Play

- **WHEN** a user adjusts a bound fader, pan control, Send amount or supported numeric instrument or effect control
- **THEN** the corresponding sounding value changes independently of other owners. Undo and redo reconcile the same binding while the run and edit remain compatible

#### Scenario: Respect owner update timing

- **WHEN** a supported next-note control changes while a note is held
- **THEN** the held voice keeps its previous value and the next note takes the edit. A control without verified timing requires replay

#### Scenario: Cancel a delivered preview

- **WHEN** a user cancels after a preview reached a sounding engine
- **THEN** the active binding returns to the committed value and no history entry is created. An unconfirmed restoration blocks competing writes and is shown as requiring recovery. A matching value alone cannot confirm restoration while an earlier preview might still apply

#### Scenario: Continue metering and repeat confirmed values

- **WHEN** a bound compatible value or gate changes through commit, undo or redo during metered loop playback
- **THEN** the same pass keeps its meter attribution. A verified repeat starts with the latest confirmed compatible state and fresh pass readings, leaving deferred values for explicit replay

#### Scenario: Enforce ownership and expose delivery failure

- **WHEN** automation owns the target, the binding has retired or the engine rejects or cannot confirm a write
- **THEN** obsolete traffic cannot affect another run or owner. An automated value refuses a competing manual edit. An unapplied committed value remains available for replay and the desktop shows the unresolved difference

### Requirement: Live mixer gate vector

The desktop SHALL publish a compatible Mixer mute or solo change as one effective gate vector. Confirmation MUST reflect the sounding run and preserve independent Score Event flags.

#### Scenario: Switch a linked gate

- **WHEN** the user changes a linked Audio header, solos a return or mutes Master during eligible playback
- **THEN** the Mixer and linked Audio views agree and the audible direct and send paths follow one confirmed gate state without editing Event flags

#### Scenario: Resolve a lost gate reply

- **WHEN** acknowledgement is lost after the engine may have adopted the vector
- **THEN** exact run-scoped readback confirms it or the change remains visibly unresolved. No delayed write can switch gates in a replacement performance
