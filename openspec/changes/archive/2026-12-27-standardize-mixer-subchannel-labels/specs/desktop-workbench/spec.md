## ADDED Requirements

### Requirement: Use Subchannel for the Mixer bus

The desktop SHALL identify a Mixer bus as a Subchannel whether it receives a strip's main output, a Send or both. It MAY call its use for parallel processing an effects return. This terminology SHALL NOT change authored names or serialized identities.

#### Scenario: Find and remove a Subchannel

- **WHEN** a composer uses Add Subchannel and opens the strip's removal command
- **THEN** visible and accessible names, history, confirmation and desktop diagnostics use Subchannel
- **AND** authored channel names remain intact, including names containing return or SubChannel

#### Scenario: Keep portable diagnostics stable

- **WHEN** the portable edit contract rejects an invalid destination
- **THEN** existing API error strings remain available to callers while desktop feedback uses the desktop name
