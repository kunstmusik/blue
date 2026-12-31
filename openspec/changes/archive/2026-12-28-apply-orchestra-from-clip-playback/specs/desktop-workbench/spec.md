## ADDED Requirements

### Requirement: Apply an eligible instrument while Clips are sounding

The desktop SHALL route explicit Apply to Audio to the same admitted Clip performance and keep its sounding source distinct from the current project draft.

#### Scenario: Edit without interrupting the performance

- **WHEN** a composer changes a qualified instrument source while its Clip is playing
- **THEN** the editor reports a pending source change without applying it automatically
- **AND** an explicit successful Apply updates later attacks while the current note continues

#### Scenario: A source request fails or outlives its run

- **WHEN** compilation is refused or a stale completion arrives after a stop, replacement or restart
- **THEN** the edited source remains recoverable and a previous result cannot claim the new run
