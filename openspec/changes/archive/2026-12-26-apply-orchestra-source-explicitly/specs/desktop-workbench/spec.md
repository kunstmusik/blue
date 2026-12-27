## MODIFIED Requirements

### Requirement: Live instrument replacement during project playback

The Player SHALL negotiate `live-orchestra-v1` and replace the eligible numeric GenericInstrument or fixed-control BlueSynthBuilder body in an existing single-assignment scheduled performance only on explicit Apply to Audio. It MUST preserve the running performance and held notes on success and definitive refusal. New attacks use the confirmed definition.

#### Scenario: Apply a compatible revision

- **WHEN** the composer presses Apply to Audio or Cmd/Ctrl+Shift+Enter in the focused eligible Orchestra body
- **THEN** Blue settles the matching pending edit once through project history and submits only the matching committed body, including when it was already saved
- **AND** the action itself creates no extra history entry and success requires a performer receipt

#### Scenario: Edit independently of audio

- **WHEN** the body changes in a draft, on ordinary project Apply, Save, selection settlement, Undo, Redo or another project command
- **THEN** Blue does not submit a replacement and still delivers eligible manual controls, gates and scheduled note moves
- **AND** returning to the confirmed body clears its Modified indication regardless of project dirtiness

#### Scenario: Identify the selected body

- **WHEN** the composer views an Orchestra body during playback
- **THEN** Blue shows Modified for different eligible text, Applying for its pending request, Failed with the reason for the matching definitive failure or Next Play with a reason for an unsupported change
- **AND** a matching confirmed body has no pending indication and stopped playback cannot inherit a prior pass's status

#### Scenario: Continue editing during preparation

- **WHEN** the user edits again, switches assignments or moves the editor between frames during a request
- **THEN** a receipt updates only the submitted version on its original pass and cannot mark newer text as applied or failed, trigger another submission or retarget another owner
- **AND** reopening the same editor reflects the actual confirmed version

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request
- **AND** rejected source remains editable and can be corrected and explicitly reapplied without restarting a healthy pass
