## MODIFIED Requirements

### Requirement: Scheduled BlueSynthBuilder body replacement

Blue SHALL admit a stable numeric BlueSynthBuilder with fixed scalar controls to scheduled instrument body replacement on explicit Apply to Audio. It SHALL additionally admit one manual scalar knob under a confirmed shared writer for the same direct-output, Mixer-off assignment and startup.

#### Scenario: Accepted instrument

- **WHEN** only the eligible body changes and the composer explicitly applies it to audio
- **THEN** held voices continue and new attacks use the new body

#### Scenario: Changed dependency

- **WHEN** the startup control identity, binding, bounds, resolution or global dependencies change, or a seed changes without the owning live writer
- **THEN** body publication is refused without replacing the running voice

#### Scenario: Apply after a manual gain change

- **WHEN** the single confirmed writer has changed the knob and an explicit eligible body revision is applied to that schedule
- **THEN** the new body uses the same installed control and latest value, the held note retains its original definition, and both voices respond to subsequent knob changes
- **AND** a definitive source refusal or initialization rollback retains the same control authority and prior healthy definition

#### Scenario: Unavailable or mismatched writer

- **WHEN** the startup lacks confirmed write capability or the catalog does not belong to the exact startup
- **THEN** the combined profile cannot start, and any faithful fallback occurs only after retirement of an unperformed attempt
- **AND** a later unresolved delivery never starts a fallback performance

#### Scenario: Replace a knob with the same saved identity

- **WHEN** an instrument knob is removed and recreated using the original widget and parameter IDs on the same assignment
- **THEN** the old writer MUST NOT accept that knob or a body compiled against it, even when saved XML is identical
- **AND** undoing the replacement restores the original owner while fresh playback can bind the replacement
