## ADDED Requirements

### Requirement: Confirmed pre-fader Send edits

Project Audio SHALL retain the last confirmed route on rejection and scope transient updates to the compiled Send.

#### Scenario: Fader isolation

- **WHEN** the dry fader falls to zero with a Pre return enabled
- **THEN** the Pre return retains its level and a parallel Post contribution falls to zero

#### Scenario: Topology edit

- **WHEN** a Send moves to a different tap or is replaced during a preview
- **THEN** the stale preview cannot affect the new owner and unsupported topology waits for replay
