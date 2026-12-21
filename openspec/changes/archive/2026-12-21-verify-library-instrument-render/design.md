## Context

The Libraries inventory has no end-to-end audio result for transferring an instrument from shared storage into a project.

## Goals / Non-Goals

Verify a disposable Unified Libraries GenericInstrument through project transfer, project history, save and reopen, CSD and offline rendering. Use existing SQLite service fixtures and managed engine PCM checks to verify the transferred sound and keep project and library state separate.

## UI scope

No visible change. Exercise existing Libraries and Orchestra controls without changing presentation.

## Decisions

Use an isolated profile and no network or audio hardware. Keep the host-dependent acceptance opt-in. Limit the result to the demonstrated instrument and transfer route.

## Risks / Trade-offs

Transfer — When a saved library instrument is copied into the project arrangement, the user can undo and redo the transfer and reopen the saved project with the same instrument.

Audio — When the reopened fixture is rendered to disk, a real WAV has the expected format, duration, pitches and silent intervals.

## Constitution and license review

Original acceptance tests using the existing desktop library helper and native engine test contracts. No runtime imports, service additions, new licenses or packaged assets.
