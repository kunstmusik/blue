## ADDED Requirements

### Requirement: Render controlled Machine sources on Pattern rows

The compiler SHALL schedule direct controlled Audio and Both Machine sources for eligible Pattern steps using the row’s effective timing and gates.

#### Scenario: Sparse rows

- **WHEN** a controlled Audio or Both Machine is triggered on two active steps with a silent gap
- **THEN** only the enabled steps schedule output and their private voices follow independent local automation

#### Scenario: Independent sources and recurring triggers

- **WHEN** two same-name active rows with distinct control values each trigger twice with overlap in either output mode
- **THEN** each occurrence uses its own row’s values and independent envelope, and no Pattern voice accepts a live editor update

#### Scenario: Row ownership

- **WHEN** a row is muted or excluded by solo while an identically named row plays
- **THEN** the inactive row contributes no events and cannot control the audible voice

#### Scenario: Render-local offset

- **WHEN** a step length is changed and the project is rendered then reopened
- **THEN** the trigger times follow the new length and the saved source start remains intact
