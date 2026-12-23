## MODIFIED Requirements

### Requirement: Blue Live authoring and trigger preparation

The project SHALL apply validated Live edits through history and prepare immutable revision-bound note batches for supported cells. A supported cell is any acyclic sound object that generates notes and whose runtimes are authorized. Preparation MUST NOT change the project.

#### Scenario: Paste an authored score

- **WHEN** a copied GenericScore is pasted into an empty slot
- **THEN** it receives a new ID and no enabled or trigger bindings

#### Scenario: Prepare a performance

- **WHEN** a requested cell is incompatible with the installed voice profile
- **THEN** preparation rejects the entire batch without publishing notes

#### Scenario: Generated cell

- **WHEN** a pattern, piano roll, JMask, tracker, PolyObject or Instance cell with note processors is triggered
- **THEN** its notes match Electron for the same tempo

#### Scenario: Unseeded random generation

- **WHEN** a cell uses an unseeded random processor or JMask draw
- **THEN** the caller's seed for the batch decides its values, and a host supplies a new seed for every batch

#### Scenario: Lexical names in a repeated JavaScript cell

- **WHEN** a cell with top-level `const`, `let` or `class` runs again in the same session
- **THEN** it succeeds, and its `var`, function and undeclared names persist

#### Scenario: Script without permission

- **WHEN** a batch contains a script cell, directly or nested, whose runtime is not authorized
- **THEN** the batch is refused with a message and no script starts

#### Scenario: Authorized script

- **WHEN** the runtime of a script cell is authorized
- **THEN** the script runs in a bounded session and its notes join the batch, or an error rejects the whole batch
