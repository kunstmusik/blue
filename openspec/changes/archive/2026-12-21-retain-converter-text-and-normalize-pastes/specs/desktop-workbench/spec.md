## ADDED Requirements

### Requirement: FTable clipboard conversion across dialog reopen

Blue SHALL normalize pasted line endings and an initial BOM, and retain editable input and output for the lifetime of the owning workbench.

#### Scenario: Multiple rows

- **WHEN** a paste contains a leading BOM and mixed line endings
- **THEN** each valid f statement is converted in order

#### Scenario: Error

- **WHEN** a row is malformed
- **THEN** the error refers to the correct row and the prior output remains editable

#### Scenario: Lifetime

- **WHEN** the dialog is reopened in its project
- **THEN** both fields retain their contents while another project remains independent
