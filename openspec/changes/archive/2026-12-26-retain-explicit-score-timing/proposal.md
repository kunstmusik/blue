## Why

A first save of a Zak or embedded CSD object can lose the explicit NOT_SUPPORTED sentinel or its repeat point in the maintained Electron writer.

## What Changes

Retain timing metadata on repeated saves and copies where both fields can be represented. Keep unsafe conversions guarded and record playback limits.

## Capabilities

### Modified Capabilities

- `project-xml` — Retain fixed timing on affected historical Score objects.

## Impact

Phase 225b affects Score object readers, writers, copies and XML parity cases. Preserve release defaults, activation and permission boundaries.
