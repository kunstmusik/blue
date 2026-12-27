## ADDED Requirements

### Requirement: Keep Live recording repair separate from trigger admission

The desktop SHALL offer normal folder consent and Missing Audio Assets for stored Live media. It MUST reject unsupported recording triggers without running scripts, submitting sibling notes, starting a second performer or arming Repeat.

#### Scenario: Repair after declining access

- **WHEN** only a disabled Live cell references a missing file and the composer declines folder access
- **THEN** no grant or edit is made and a later manual repair can use a separately chosen folder without authorizing scripts

#### Scenario: An unsupported batch leaves the powered session usable

- **WHEN** a composer triggers or attempts to repeat an enabled batch containing a recording
- **THEN** the unsupported source is identified without asking for script access or submitting the batch
- **AND** a subsequent explicit Trigger Selected on an eligible sibling can sound through the same powered session
