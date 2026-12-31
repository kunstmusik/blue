## Why

Matching a translated engine sentence can hide a failed pass or misclassify an unrelated fault. Preference failures can leave users unaware that a change was temporary.

## What Changes

- Classify pass errors by reason and count with backward compatible handling and tests for replaced runs and unrelated failures.
- Exercise persistence failure and recovery across preferences, preserving each writer’s ordering contract.
- Run applicable shared engine, host and desktop checks and record native platform limits.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Reliable pass errors and preference failure reporting.

## Impact

Shared engine event, desktop interpretation and persistence error feedback. Existing protocols and installed clients remain compatible.
