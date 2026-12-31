## Why

A composer can save a looping Original audio cell, but the Clips launcher currently refuses that cell before preparing its bounded reader. The existing managed engine can repeat it without additional file access.

## What Changes

Restart already playing Clips on fresh From Start requests, including the active members of a scene. Accept Loop as well as One Shot for the current single dry stereo WAV bin. Check Playback assesses the period without touching media. The managed launcher repeats the captured excerpt until stopped. Keep changes to sounding media pending until a fresh launch.

## Capabilities

### Modified Capabilities

- `csd-generation` — Original audio bin preparation.
- `host-execution` — Reader ownership for a launched audio bin.
- `desktop-workbench` — Audio bin launch from Clips.

## Impact

Phase 258a changes portable qualification and native shared launcher publication. Preserve project XML, history, grants, existing controls and engine protocol. Multiple Tracks, mixed scenes, live audio replacement and Score handoff remain separate work.
