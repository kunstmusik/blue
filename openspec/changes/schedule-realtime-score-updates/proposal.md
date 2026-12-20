# Phase 74 — Schedule Score revisions on the shared engine

## Why

The ordinary server can play a complete score and change controls, but it cannot safely replace future notes by resending score text. Composers need a future edit to take effect exactly once without disturbing a sounding note.

## What Changes

- Prepare one bounded, supported scheduled Score for the shared engine used by Electron. Compare the prepared revision, target attribution and clock against the live TypeScript path.
- Publish a change to a future note under one transport owner. Prove applied, rejected, superseded and unknown outcomes with real engine state and captured audio.
- Keep automatic selection conservative. Unqualified projects keep the established playback path. Full Clips switching, stock shared playback and hot graph changes have separate acceptance criteria.

## Capabilities

### Modified Capabilities

- `csd-generation` adds validated preparation of scheduled Score candidates.
- `host-execution` adds negotiated shared publication and authoritative applied state.
- `desktop-workbench` preserves the normal PianoRoll gesture and shows applied and requested playback status.
- `project-editing` admits a narrowly qualified future note edit with reversible runtime reconciliation.

## Impact

Builds on Phases 71–73 in Rust, native host code and the GPUI playback coordinator. Reuse the versioned engine and existing controls. Preserve saved projects, ordinary automation, offline output and raw CSD playback. No new engine protocol, authoring UI, third-party code or runtime grant is proposed.
