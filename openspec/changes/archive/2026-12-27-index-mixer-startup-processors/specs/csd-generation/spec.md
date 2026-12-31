## ADDED Requirements

### Requirement: Indexed startup processor ownership

Eligible running Mixers SHALL initialize each enabled startup processor once in indexed Opcode storage. Each admitted site SHALL process its ordered entries by the confirmed token independently of the current placement, preserving control binding, processor state and Master-last scheduling.

#### Scenario: Reorder or move a retained processor

- **WHEN** a supported edit reorders a retained processor or transfers it between eligible sites
- **THEN** the running processor uses its existing initialized element, follows the new order at the confirmed frame and preserves its memory

#### Scenario: Non-processor entries

- **WHEN** the stream includes a Send, a retired entry, a bypassed hole or a new reusable processor
- **THEN** the Mixer does not read an uninitialized element and keeps the native Send and replacement paths distinct
