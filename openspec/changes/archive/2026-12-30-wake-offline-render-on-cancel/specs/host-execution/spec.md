## ADDED Requirements

### Requirement: Wake a cancelled offline render

The desktop SHALL notify a waiting offline render worker when its job accepts cancellation without requiring the next periodic process poll. Cancellation SHALL preserve destination ownership and isolate subsequent jobs.

#### Scenario: Cancellation races the worker wait

- **WHEN** a job accepts cancellation just before or during its worker's process wait
- **THEN** the notification releases that wait and the worker retires its child and cleans staging before reuse
- **AND** the cancelled job does not publish or signal a later job

#### Scenario: Publication already owns the output

- **WHEN** the worker claims publication before a cancellation request
- **THEN** the request is declined and cannot interrupt publication

#### Scenario: Unix offline child writes to an idle progress stream

- **WHEN** new progress arrives while the Unix offline reader waits
- **THEN** the reader can receive the report without waiting for a periodic poll
- **AND** cancellation can release the reader even if a writer remains open
