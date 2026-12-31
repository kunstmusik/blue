## ADDED Requirements

### Requirement: Independent control of sibling Pre Sends

The managed Score session SHALL preserve the other Send and held notes through a qualified edit, rejection, cancellation or undo affecting either source Pre Send.

#### Scenario: Reject and correct a retarget

- **WHEN** a stale routing revision is refused and a current retarget follows
- **THEN** the previous contributions persist through refusal and the confirmed update changes only the intended path in the same pass

#### Scenario: Retire a preview

- **WHEN** a previewed second Pre Send moves to Post during a deferred edit
- **THEN** its overlay retires without writing to its sibling
- **AND** undo permits a new independent preview without reviving the stale one

#### Scenario: Reject, detach and edit the other Send

- **WHEN** an amount and destination update is refused, its owner subsequently moves off the compiled site or is deleted, and the other Send changes
- **THEN** the detached Send keeps the last confirmed destination, amount and enabled state through the sibling update
- **AND** the new graph computes gates for those retained routes without restoring a transient preview or rejected effect rack

#### Scenario: Preserve the confirmed strip output and mute

- **WHEN** the engine refuses a strip change and its output becomes unavailable or its owner disappears
- **THEN** a later Send edit uses the last accepted output and keeps a departed strip's confirmed mute
- **AND** a departed Solo releases its peers, and a gate closed by another Solo is not itself a mute
