## ADDED Requirements

### Requirement: Preserve bound Master Post owners during live changes

The managed Score session SHALL retain each bound Master Post processor and its compiled writer through qualified bypass, reorder and route updates. A cold definition MUST NOT introduce a parameterized processor.

#### Scenario: Bypass and reorder around a held note

- **WHEN** the composer changes a bound knob, bypasses and restores its effect and moves it around a literal effect
- **THEN** the confirmed chain uses the same owner and the current control value without restarting the note

#### Scenario: Reject an unbound replacement

- **WHEN** an edit would remove, replace or introduce a compiled gain writer
- **THEN** the playing pass keeps the prior processor instead of redirecting that writer
- **AND** restoring the qualified chain permits further supported edits

#### Scenario: Restore a cancelled preview safely

- **WHEN** a composer cancels an effect gain preview and the engine declines the restore, including when another channel has a pending edit
- **THEN** the worker keeps the confirmed value, reports the failure and stays available for a correction
- **AND** a bypassed gain or closed strip or Send cannot reopen over the declined attenuation
- **AND** a fixed processor due for bypass cannot receive a louder gain before its bypass is confirmed

#### Scenario: Reuse an authored widget ID

- **WHEN** a newly designed or copied knob uses the ID and parameter text of an earlier knob
- **THEN** only the original knob can drive the processor, including after Undo restores it
