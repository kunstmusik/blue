## Why

Python and Clojure account for 41 first diagnostics. Later blockers are unknown.

## What Changes

- Require named, digest-pinned cases and explicit Java authorization before producing Java observations.
- Use the existing Java adapter on controlled fixtures and specifically reviewed examples. Record generation failures independently.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Reviewed Java compatibility observations.

## Impact

The owner authorized Java generation only on individually reviewed, digest-pinned, side-effect-free examples. Never enable arbitrary external commands. Stage exact bytes, preserve originals and check first diagnostics.
