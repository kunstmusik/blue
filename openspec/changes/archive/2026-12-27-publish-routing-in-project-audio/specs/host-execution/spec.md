## ADDED Requirements

### Requirement: Admit shared routing in a single Project Audio session

The host SHALL publish a supported parked launcher and its matching active routing plan before announcing readiness. It SHALL carry the acknowledged Mixer revision through subsequent shared operations and preserve existing fixed startup where unsupported before publication.

#### Scenario: Retain audio through a Send

- **WHEN** a held Clip is sent to a new Subchannel in parallel with its direct output and the Send is undone
- **THEN** the combined output follows the intended levels and returns to dry without a new voice or session

#### Scenario: Use shared controls after routing

- **WHEN** a shared transaction follows a confirmed route
- **THEN** the transaction uses the last completed Mixer revision even after several route revisions and cannot transfer to an unrelated session

#### Scenario: Ambiguous reply

- **WHEN** a post-publication operation loses its acknowledgement
- **THEN** the host retires the uncertain pass without opening a fallback performer
