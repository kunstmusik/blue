## MODIFIED Requirements

### Requirement: Remember MIDI device choices

Blue SHALL keep eligibility separate from an explicit per-source startup preference and from the active connection. Discovery and reconnection SHALL be manual by default.

#### Scenario: Disabled input

- **WHEN** a user commits a disabled input
- **THEN** the active source releases any held notes and cannot reopen until enabled
- **AND** enabling it again does not imply startup consent

#### Scenario: Reconnect

- **WHEN** a saved input reappears after loss or failed discovery
- **THEN** the app requires a fresh connection decision

#### Scenario: Restore selected inputs once

- **WHEN** a user has saved startup choices and the first active visible MIDI Input pane qualifies with Project Audio ready after launch
- **THEN** Blue attempts a single fresh scan and opens only enabled selected sources with unique matching identity and unchanged name
- **AND** it reports missing, ambiguous or denied sources without retrying or opening an alternate source

#### Scenario: Invalidate pending restoration

- **WHEN** the originating frame, document, run or MIDI settings change before scan completion
- **THEN** the stale result cannot open an input or transfer to a different project

#### Scenario: Keep manual defaults

- **WHEN** preferences lack explicit startup choices or a package probe runs
- **THEN** no startup discovery or device connection takes place

#### Scenario: Choose manual discovery instead

- **WHEN** the user requests Rescan in Program Settings or Scan MIDI Inputs before automatic discovery
- **THEN** even failed discovery consumes startup for this launch across all windows without changing saved choices

#### Scenario: Protect source consent

- **WHEN** a preference device key repeats or the live selected source has no reliable label, changed label or ambiguous ID
- **THEN** Blue does not automatically open that device
