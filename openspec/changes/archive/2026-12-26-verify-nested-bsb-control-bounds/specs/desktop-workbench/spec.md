## MODIFIED Requirements

### Requirement: BSB group and text bounds

Blue SHALL compare rendered and configured bounds for nested groups including padding, title, controls, banks, zoom and hit testing. Instrument and effect canvases SHALL preserve authored dimensions and text sizes while deriving each group axis from its own minimum and all resolved children. Design and performance SHALL use consistent displayed extents after accounting for the active group origin.

#### Scenario: Nested groups

- **WHEN** a control exceeds its configured group
- **THEN** all ancestors reserve the child extent with padding and preserve the control hit boundary

#### Scenario: Mixed caption

- **WHEN** a native or missing family occurs beside another styled run
- **THEN** the next run starts at the previous run's actual advance

#### Scenario: Different children determine the two group edges

- **WHEN** a line selector and an XY control with a readout extend different edges of a nested group
- **THEN** each ancestor reserves both extents with its own padding and counts each title, selector and readout once
- **AND** scrolling, zooming and navigating into the group preserve the displayed control boundaries without changing stored dimensions
- **AND** the visible selector remains usable and pressing the XY readout does not drag the plane

#### Scenario: Small authored text and alternate choices

- **WHEN** a composer switches between short and long dropdown choices beside a small styled label with a missing face
- **THEN** the trigger reserves the widest choice at its authored size and keeps the same bounds across selections
- **AND** the label retains its authored size and emphasis with a fallback face
