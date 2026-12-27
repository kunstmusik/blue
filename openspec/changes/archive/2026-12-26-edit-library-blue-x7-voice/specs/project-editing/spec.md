## ADDED Requirements

### Requirement: Detached BlueX7 common voice edits

The portable resource editor SHALL prepare Algorithm, Key Transpose and Feedback changes on a detached BlueX7 instrument together with supported metadata as one validated replacement. It SHALL preserve the source and every unrelated authored field.

#### Scenario: Retain voice data through a combined edit

- **WHEN** a valid manual control change and a comment change are prepared and the resulting instrument is reloaded
- **THEN** the requested values survive with the original parameter identities, automation curves, operator settings, enabled state and post code
- **AND** submitting unchanged values alone produces no change

#### Scenario: Reject an unsafe combination

- **WHEN** a request includes a wrong resource kind, duplicate or unsupported target, invalid companion field, change to an automated value or integer outside Algorithm 1–32, stored transpose 0–48 or Feedback 0–7
- **THEN** preparation rejects the whole request without publishing a partial result

#### Scenario: Transfer two versions independently

- **WHEN** the original and revised saved voices are pasted into the same Orchestra
- **THEN** the assignments have independent parameter identities and undo and redo of the second paste preserve the first and restore the second with its own identities
- **AND** after project save and reload each assignment retains its settings and both realtime and disk CSD use the corresponding algorithm, transpose and feedback
