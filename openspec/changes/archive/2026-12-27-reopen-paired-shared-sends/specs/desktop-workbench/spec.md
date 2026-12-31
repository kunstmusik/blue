## ADDED Requirements

### Requirement: Keep the two saved Send amounts independent

Shared desktop playback SHALL reconcile both admitted manual Sends through the existing ordered handover, including changes to the second amount alone.

#### Scenario: Pending or active edit

- **WHEN** the user changes just the Post amount before startup completes or edits a Send on the admitted pair
- **THEN** the other Send retains its contribution, cancellation restores the earlier amount and history can revisit a committed change without restarting the sounding source

#### Scenario: Incompatible proposal

- **WHEN** a different saved layout is proposed before the original graph is confirmed
- **THEN** the desktop keeps the earlier graph and defers the proposed layout without applying a later amount to the wrong Send
