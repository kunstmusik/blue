## ADDED Requirements

### Requirement: Unified placement at shared playback startup

Qualified saved shared processors SHALL be emitted using the same ordered bank and placement semantics as Score startup while retaining their own writer and lifetime authority.

#### Scenario: Shared owner away from Master

- **WHEN** a qualified saved processor starts on a Subchannel and later moves
- **THEN** the original processor remains initialized once and appears only at the confirmed position, with Master last

#### Scenario: Mismatched startup

- **WHEN** a foreign writer, incompatible active automation or stale owner is proposed
- **THEN** no unqualified shared processor is installed and the existing fallback or refusal remains available
