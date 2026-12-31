## Why

A composer can load tempo and meter events but needs to create and revise them before audition and render.

## What Changes

Add reversible project timing edits and the Score controls for tempo and meter. Preserve object beat positions on meter edits, apply performed timing on tempo edits and refresh ruler and transport projections. Keep live schedule replacement separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers Project timing edits.
- `desktop-workbench` covers Score timing controls.

## Impact

Portable project editing, desktop project sessions, GPUI and differential coverage. Keep existing file formats and host boundaries.
