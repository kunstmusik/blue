## ADDED Requirements

### Requirement: Keep embedded Track audio aligned through Clip handoff

A supported embedded Track SHALL retain its own Mixer path during a shared Score and Clip handoff. A compatible routing change SHALL NOT wait for launch quantization.

#### Scenario: Wait for a bar

- **WHEN** a later Clip launch is reserved on a sounding Track and a supported route is applied
- **THEN** the new mix is heard before launch, the Clip takes over on its boundary, and an independent held Track remains continuous

#### Scenario: Return to Score

- **WHEN** the Track returns from a Clip after a route change
- **THEN** only the expected subsequent Score attacks join the existing performance and the correct routes survive Undo and Redo

#### Scenario: Transport lifecycle

- **WHEN** a qualified shared performance pauses, wraps or restarts
- **THEN** audio and receipts agree with the participating sources and a stopped run cannot control its successor
