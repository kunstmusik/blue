## ADDED Requirements

### Requirement: Live Master effect insertion during project playback

The Player SHALL negotiate `qualified-live-mixer-start-v1`, `live-mixer-v2` and `live-mixer-instr-v1` and reconcile eligible committed revisions without restarting the performance. Reserve the initially empty Master post-effect site for a qualified stereo mix. Insert a compatible gain effect, bypass or remove it, and hear the committed chain without a restart.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

#### Scenario: Older engine

- **WHEN** the selected engine cannot start a qualified live mixer
- **THEN** use ordinary playback before any sound begins and never launch a second performance after a successful start
