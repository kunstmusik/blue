## ADDED Requirements

### Requirement: Exact consumption of routed Mixer gates

The routing projection SHALL consume exactly the supplied enabled Send and output gates in the order used by the project Mixer.

#### Scenario: Distinguish paths

- **WHEN** a mixture of enabled and disabled Pre and Post Sends is projected under Solo
- **THEN** the enabled Sends precede the owning output and the terminal Master consumes the final output gate

#### Scenario: Reject a size mismatch

- **WHEN** a supplied gate list is too short or too long
- **THEN** preparation returns a diagnostic and cannot publish an incomplete or misaligned candidate
