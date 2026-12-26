## ADDED Requirements

### Requirement: Render controlled Both Machines repeating themselves or placed directly inside repeating PolyObjects

The compiler SHALL schedule controlled Both Machines repeating themselves or placed directly inside repeating PolyObjects with isolated occurrence timing and bounded expansion.

#### Scenario: Self-repeating Machine

- **WHEN** a controlled Both Machine has its own Repeat or RepeatClassic behavior in an ordinary layer
- **THEN** generation succeeds for both outputs with isolated automation for each occurrence

#### Scenario: Repeated placement

- **WHEN** a controlled Both Machine plays in consecutive PolyObject repeats
- **THEN** each audible occurrence produces both outputs with the expected local automation and no private voice collision

#### Scenario: Clipped repeats

- **WHEN** the render window excludes an entire repeat and cuts the last one
- **THEN** excluded events are silent and the surviving output follows the reference window and release policy

#### Scenario: Bounded generation

- **WHEN** the occurrence count exceeds the supported expansion limit
- **THEN** generation fails deterministically without publishing a partial plan
