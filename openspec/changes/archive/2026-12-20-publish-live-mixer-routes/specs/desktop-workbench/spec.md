## ADDED Requirements

### Requirement: Live mixer routing during project playback

The Player SHALL negotiate `live-mixer-routing-v1` and reconcile eligible committed revisions without restarting the performance. Reassign a channel output between eligible fixed mixer destinations. Preserve a complete acyclic graph and the playing score during publication.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

#### Scenario: Keep the live Master effect when switching a destination

- **WHEN** the source changes between an existing return and Master on an eligible session
- **THEN** the joint route and effect candidate retains the current Master Post owner and independent fader controls

#### Scenario: Engine supports only fixed inserts

- **WHEN** the engine refuses the optional routing capability before playback but supports fixed live effects
- **THEN** the same authored mix can play with fixed live insertion still available
