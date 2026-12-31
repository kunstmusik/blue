## ADDED Requirements

### Requirement: Qualify the initial site of an inserted automated Score gain

For an eligible empty-start ordinary Score graph the model SHALL support a single qualified automated gain on either Pre or Post of a Source, Subchannel or Master. The proposed site SHALL include the exact strip, tap and preceding Send count in authored order.

#### Scenario: Paste next to a Send

- **WHEN** an eligible gain is pasted before or after a Send
- **THEN** only paths downstream of the inserted gain receive its processing
- **AND** disabled Sends retain their position and Master remains last

#### Scenario: A control edit cannot move an installed writer

- **WHEN** a candidate for the installed gain refers to another placement or a changed route
- **THEN** the control update is rejected without changing the confirmed graph or taking authority over another parameter

#### Scenario: Release follows a pending point on the same processor

- **WHEN** an eligible gain receives a point edit immediately followed by removal of automation
- **THEN** the authored projection retains the released amount and allows Undo after the updates succeed
- **AND** it grants no independent manual-only placement or control of a different pass
