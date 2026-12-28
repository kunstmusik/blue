## ADDED Requirements

### Requirement: Publish native Mixer string and numeric controls together

The native Mixer SHALL stage a retained processor's scoped selector and gain on a common preparation fence. The running processor SHALL observe both updated values at the same adoption boundary.

#### Scenario: Change between names of equal length

- **WHEN** an existing processor compares the selector by content and receives a different equal-length name and gain together
- **THEN** the old pair remains audible before publication and the first adopted block reflects the new pair

#### Scenario: Cancel or reject an old request

- **WHEN** a staged revision is cancelled or a stale control targets the previous revision
- **THEN** neither value from that request replaces the confirmed pair
