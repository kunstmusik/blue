## ADDED Requirements

### Requirement: Apply an instrument body while controlling its gain

An eligible scheduled BlueSynthBuilder with one fixed knob binding and a confirmed manual writer SHALL keep Apply to Audio and live control independently available on the same performance.

#### Scenario: Adjust gain with pending source

- **WHEN** a composer adjusts, cancels or undoes a knob change while edited instrument code is pending
- **THEN** the knob follows its normal preview, restoration and history rules without publishing the code or changing the acknowledged body
- **AND** only explicit Apply to Audio can replace the definition for later notes in this pass

#### Scenario: Interleave an Apply with control edits

- **WHEN** the composer applies eligible code after a committed gain edit and adjusts the gain again during publication
- **THEN** the latest confirmed gain stays effective and a body receipt cannot overwrite the knob or clear a newer draft
- **AND** source approval, refusal or rollback adds no project edit

#### Scenario: Retire a pass or lose eligibility

- **WHEN** the performer is retired, the assignment is replaced or a binding is no longer compatible
- **THEN** a stale Apply or knob reply cannot mutate the new owner or report a new body as sounding
- **AND** an ineligible pass explains Next Play while retaining supported control behavior
