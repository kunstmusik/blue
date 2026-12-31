## ADDED Requirements

### Requirement: Verified Windows exFAT export

Blue SHALL support new offline exports to local Windows exFAT directories with verifiable identity, preserve competing files and refuse publication when ownership cannot be checked.

#### Scenario: Publish validated audio

- **WHEN** the composer exports to a free name on a verified local exFAT volume and the parent remains unchanged
- **THEN** the completed WAV retains its validated samples and private staging is cleaned up

#### Scenario: Refuse a changed destination

- **WHEN** the selected parent no longer matches or a competing file appears before publication
- **THEN** Blue refuses publication without replacing the competing entry or removing unrelated content
