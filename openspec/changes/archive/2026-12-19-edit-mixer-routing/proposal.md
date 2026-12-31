# Phase 61 — Subchannels and output routing

## Why

Composers need to create, connect, rename and remove returns without breaking inbound paths or silently redirecting code.

## What Changes

- Validate proposed output and send graphs, including dormant edges, with one portable policy.
- Add the output chooser and subchannel commands, preserving route, history, effect and automation identity through topology changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers atomic mixer graph edits and reference checks.
- `desktop-workbench` covers subchannel management and output assignment.

## Impact

Uses Phase 57 strip keys and the project effect lifecycle through Phase 60. Keep the XML name representation. Defer send authoring to Phase 62 and hot routing to a separate engine change. Use original work in the existing license scopes. No new dependencies or assets are planned.
