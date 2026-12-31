## ADDED Requirements

### Requirement: Automation ownership on a running pass

An ordinary `EngineSession` SHALL create and delete automation definitions for the compiled channels of its running pass and keep its catalog equal to the confirmed state of the engine.

#### Scenario: Delete a definition

- **WHEN** the owner of a sounding definition removes it
- **THEN** the engine stops driving the channel and later control writes to it are accepted

#### Scenario: Create a definition

- **WHEN** automation is enabled for a compiled channel without a definition
- **THEN** the engine drives the channel from the curve at the current pass time and manual writes are refused

#### Scenario: Refusal

- **WHEN** the engine declines one operation
- **THEN** the catalog keeps the previous owner of that channel and the pass continues

#### Scenario: Unconfirmed operation

- **WHEN** the reply to a creation or deletion is lost
- **THEN** the pass is retired before any other write
