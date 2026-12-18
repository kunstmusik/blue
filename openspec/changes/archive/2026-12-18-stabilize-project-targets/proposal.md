# Stable project target identity

## Why

Two identically named objects must stay distinct when a composer changes their order. Current text and timeline projections independently count objects.

## What Changes

Assign document-local keys for authored placements, containers and instrument assignments. Project the timeline and text targets from the same ordering, preserving wire shapes. Keep runtime keys out of XML.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers stable project target identity.

## Impact

Blue-owned GPL-3.0-or-later work using the current Electron reference and existing dependencies. Keep the MIT data notice, XML compatibility, engine isolation, Java opt-in and release defaults.
