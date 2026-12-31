## ADDED Requirements

### Requirement: Apple silicon desktop check scheduling

An ordinary develop push SHALL request one Apple silicon job each for GPUI including host MIDI, test packaging and stock Csound. The historical reference workspace MAY run separately. Other platforms SHALL retain independent host checks.

#### Scenario: Native host and desktop MIDI coverage

- **WHEN** a Mac desktop verification runs
- **THEN** it checks the portable dependency boundary, tests the physical MIDI adapter without hardware and verifies desktop MIDI routing and the full app

### Requirement: Desktop macOS runner recovery

Blue SHALL report macOS queue and execution durations, cancellations and acquisition misses separately. Automated retries SHALL require a completed desktop failure with only confirmed unassigned macOS acquisition cancellations, a fresh attempt check after a delay and at most two retries. Write permission MUST stay separate from build jobs.

#### Scenario: No hosted Mac is assigned

- **WHEN** GitHub records an acquisition failure for a cancelled Apple silicon job with no runner or steps
- **THEN** a current eligible failure can retry after backoff without rerunning successful jobs or changing the commit

#### Scenario: Recovery would repeat unrelated work

- **WHEN** a job has run and failed, a cancellation is unexplained, the run is stale or the budget is exhausted
- **THEN** the listener reports the outcome without requesting another attempt

#### Scenario: GitHub repeats old job records

- **WHEN** a retry carries over an earlier success
- **THEN** runner and queue totals count the original execution only once
