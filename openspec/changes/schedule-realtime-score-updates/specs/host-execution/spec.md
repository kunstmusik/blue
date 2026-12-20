## ADDED Requirements

### Requirement: Reconcile scheduled Score playback with the shared engine

Only a qualified shared session SHALL accept scheduled Score revisions. A successful submission MUST be distinguished from actual adoption under the current owner, run and revision. At most one performer and one authority per control may drive each playback request.

#### Scenario: Qualify the current program

- **WHEN** the selected device, compiled program, capabilities or live session is ineligible before the first performance
- **THEN** an ordinary run can start only after full retirement of the attempt, while Play is still current and ordinary playback preserves the requested music
- **AND** lack of support is reported when no faithful path is available

#### Scenario: Hear exactly one attack

- **WHEN** a revision is confirmed applied ahead of both old and new onsets in one pass while an earlier note sustains
- **THEN** the engine reports that revision as applied and the capture contains one attack at the new time, none at the old time and no interruption to the earlier voice

#### Scenario: Recover from uncertain publication

- **WHEN** a reply is lost, acceptance is delayed across Stop or a retained result is no longer available
- **THEN** the host reconciles the original identity with authoritative state or reports uncertainty and retires the affected session
- **AND** no blind retry, fallback performance or stale callback can double-schedule an event or change a replacement run
