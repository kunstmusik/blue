## ADDED Requirements

### Requirement: Consume previous launcher controls before dispatch

The Clips worker SHALL observe command retirement before it releases queued launch, Stop, Return and cancellation actions. It SHALL compare affected Track activations before allowing a delayed job to alter deferred work.

#### Scenario: Fast Stop during an unobserved relaunch

- **WHEN** a Stop naming the previous activation arrives while a same-instance relaunch awaits native consumption
- **THEN** the worker retains the job until consumption and cancels the stale Stop without silencing the relaunched voice

#### Scenario: Unrelated quantized reservation

- **WHEN** a pending launch on another Track has been consumed but awaits its crossing
- **THEN** a valid scoped Stop and ticket-based cancellation remain available without waiting for that crossing

#### Scenario: A responsive peer stops consuming commands

- **WHEN** successful IPC polls keep showing an unretired command beyond the configured request timeout
- **THEN** the launcher retires the untrustworthy pass instead of leaving queued controls blocked indefinitely
