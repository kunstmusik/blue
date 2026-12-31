## Why

An isolated attack exactly on the first selected recording frame disappears in Rust Sync. The Phase 209b comparison found differences from Electron even with a single reader. The first authored transient should survive without replaying it at the opposite end.

## What Changes

Preserve a short native-pitch attack in generated Sync readers for ordinary and prepared Track playback. Keep the bounded, silence-padded spectral body, existing fades, playback eligibility and full Re-Pitch tail.

## Capabilities

### Modified Capabilities

- `csd-generation` — Preserve the selected attack of a Sync AudioClip.

## Impact

Phase 209c changes generated audio for Sync near pass entry. Existing XML, operation and protocol contracts remain unchanged.
