## MODIFIED Requirements

### Requirement: Audio bin launch from Clips

Player SHALL route an eligible one-shot or looping bin through the existing launcher and preserve the current transport on failed admission.

#### Scenario: Denied media

- **WHEN** the user launches without a grant or the engine lacks the reader capability
- **THEN** a diagnostic identifies the failure and no second player starts

#### Scenario: Stop and replay a looping audio bin

- **WHEN** the selected recording changes on disk after the loop starts
- **THEN** repeats retain the captured bytes until stopped and a fresh authorized run uses the current recording

#### Scenario: Edit after queuing

- **WHEN** the user edits a looping audio bin after an initial or subsequent launch has been queued
- **THEN** the admitted launch and repeats retain their submitted snapshot subject to grant and cancellation checks, further launches on that session are refused, and Track Stop remains available
- **AND** Track Stop keeps the session while global Stop retires it so fresh playback uses the edit

#### Scenario: A delayed action after relaunch

- **WHEN** a delayed bin, Track Stop, scene or Return action arrives after an affected Track has restarted the same instance
- **THEN** Clips rejects the stale action even after later polls omit the launch receipt
- **AND** ordinary clock ticks and unrelated Track launches preserve the action, while a partially cancelled scene requires a fresh cancellation for its remaining members
- **AND** the worker checks its own latest observation before an action can cancel or mark deferred launches and again before releasing a deferred launch, including when the panel has yet to poll
