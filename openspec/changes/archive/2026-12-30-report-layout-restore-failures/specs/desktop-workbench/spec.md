## ADDED Requirements

### Requirement: Actionable desktop layout recovery

The desktop SHALL explain failed layout restoration without blocking use of the recovered workspace or exposing raw errors.

#### Scenario: A saved layout cannot be used

- **WHEN** a workbench first needs a layout file that could not be read or accepted
- **THEN** it identifies the affected layout, explains session-only changes and points to Reset Windows without repeated prompts
- **AND** automatic writes preserve the rejected file until explicit reset and unrelated profiles can still persist changes

#### Scenario: Reset releases saved settings

- **WHEN** the current workbench or a sibling resets the layout
- **THEN** the notice stops reporting settings released by that reset
- **AND** a different profile’s panel layout stays protected and its visible notice still identifies that file

#### Scenario: A floating window fails to reopen

- **WHEN** the current workbench returns stranded panels to the dock during restoration
- **THEN** it gives one nonblocking notice explaining where to find the panels and how to float them again
- **AND** stale or cancelled restoration does not report a failure
