# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Reconcile committed automation while playing

The desktop SHALL apply compatible committed edits, undo and redo to the sounding automation as one verified update. It MUST preserve playhead and run identity and report rejected, uncertain or deferred delivery with a recovery action. An unconfirmed definition MUST NOT be presented as the audible result.

#### Scenario: Update a curve during a sounding note

- **WHEN** a point or a group of points changes on already installed compatible definitions, including undo and redo
- **THEN** the sounding values follow the accepted definitions on the current playback clock and according to the owner's verified update timing. Held notes keep sounding without a restart or playhead move

#### Scenario: Keep a batch together

- **WHEN** a multi-line edit cannot be applied atomically because a target, payload, budget or required operation is unsupported
- **THEN** no subset is deliberately sent. The committed edit remains available in history and explicit replay applies it in full

#### Scenario: Preserve authority during failure and replacement

- **WHEN** a write is uncertain, Stop or a newer run retires the binding, or removing an active definition is deferred
- **THEN** obsolete replies cannot publish or unlock another run, and competing writes remain blocked for a target currently or possibly owned by automation. If delivery is ambiguous, explicit replay starts only after safe retirement of the old run

#### Scenario: Continue metering and repeat confirmed automation

- **WHEN** compatible automation-only commits, undo and redo occur during a metered loop, followed by a verified repeat
- **THEN** readings preserve attribution within the sounding pass. The next pass starts with fresh meter identity and the latest confirmed compatible definitions, leaving deferred edits for explicit replay

#### Scenario: Preserve ownership below the definition threshold

- **WHEN** an enabled curve yields fewer than two authored or projected points
- **THEN** the initial value remains automation-owned even without an installed definition. An edit crossing the definition threshold takes effect on explicit replay

#### Scenario: Cancel a lane gesture

- **WHEN** a draft drag is cancelled before commit
- **THEN** the audible definition, project revision and history remain unchanged
