## ADDED Requirements

### Requirement: Admit the retained Subchannel delay at its saved site

The host SHALL verify a saved Subchannel delay against its compiled site and preserve its running instance when a manual Send feeding it changes destination.

#### Scenario: Keep the tail

- **WHEN** a Send switches from the Subchannel to Master during a held note
- **THEN** the source continues, the previous stereo delay drains and the new level reaches Master in the same run

#### Scenario: Reject unsafe placement

- **WHEN** the proposed compiled processor differs from the verified site or generation
- **THEN** the host refuses to acknowledge a different processor and retains the healthy owner where possible
