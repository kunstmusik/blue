## ADDED Requirements

### Requirement: Publish a private live Mixer recording

The host SHALL only install the qualified sample reader for a matching authorized capture and current routing proposal. It SHALL send a generated private recording name as a bound value and keep the authored reference out of the running program.

#### Scenario: Install a private sample

- **WHEN** a current eligible routing proposal has a verified capture and available staging capacity
- **THEN** the host stages bounded audio without unrelated source metadata, publishes the reader with routing and retains the private file until safe cleanup

#### Scenario: Correct a refused sample

- **WHEN** the captured source changed or the supplied authorization does not match the request
- **THEN** the host refuses the insertion without replacing the sounding rack
- **AND** a fresh eligible correction can be applied without restarting the performance
