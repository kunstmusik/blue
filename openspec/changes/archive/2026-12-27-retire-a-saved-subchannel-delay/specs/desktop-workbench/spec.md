## ADDED Requirements

### Requirement: Removing and restoring a saved Subchannel delay

The desktop SHALL support removing the original enabled stereo delay from its admitted shared Subchannel Pre path, without restarting a held Clip, and restoring the same authored effect with fresh audio state on Undo after retirement.

#### Scenario: Remove and undo during playback

- **WHEN** the removal is acknowledged and the composer undoes the edit
- **THEN** the source, Send and Subchannel retain their identities, the original processor retires, and the restored processor first emits samples from its new lifetime

#### Scenario: Reject a different processor

- **WHEN** a replacement, stale proposal or conflicting change cannot prove ownership
- **THEN** the engine does not transfer the saved processor’s state to the new entry and an unrelated edit cannot publish an earlier refused change
