# Phase 60 — New effects and project clipboard

## Why

Editing the two existing Gain inserts works, but a composer cannot create a new effect or reuse an edited copy on another strip.

## What Changes

- Add a detached New Effect draft and append the effect only on OK.
- Support Duplicate, Copy, Cut and Paste for project effects with independent widget and parameter ownership.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers effect construction, safe cloning and insertion into a keyed chain.
- `desktop-workbench` covers new Effect and project effect transfer in Mixer.

## Impact

Extends Phases 52–57 in the model, bindings and desktop. This slice uses the owning project’s clipboard. Library, cross-project transfer, send commands and UDO authoring remain separate. Use original work in the existing license scopes. No new dependencies or assets are planned.
