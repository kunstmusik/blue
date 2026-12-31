## ADDED Requirements

### Requirement: Retain panners in the dynamic Mixer companion

A supported stereo Score with compiled pan controls SHALL preserve its existing panner code and processing order when compiled for routing. Ordinary saved CSD and project data MUST remain unchanged.

#### Scenario: A source with Pre and Post taps

- **WHEN** a compiled panned strip feeds a dynamically installed Send
- **THEN** the appropriate Pre or Post signal remains upstream of the original strip panner
- **AND** the main output, gate and meter include the original pan matrix and full-scale convention

#### Scenario: Incompatible panning

- **WHEN** a new route requires a writer the pass did not compile or cannot authorize
- **THEN** the unsupported change is deferred without substituting a different stereo mode
