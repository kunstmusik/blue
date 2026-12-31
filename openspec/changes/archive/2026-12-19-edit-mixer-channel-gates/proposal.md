# Phase 57 — Channel identity and linked gates

## Why

Composers can inspect channels but cannot mute or solo them from Mixer. Later operations must still reach the correct strip after its position changes.

## What Changes

- Expose stable document-local strip targets for Track lists, Orchestra, subchannels and Master. Complete group labels, linked group rename and Extra render time.
- Make mute, solo and derived routing state agree with the score header and generated gates.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers strip identity, linked group names, tail duration and gate operations.
- `desktop-workbench` covers mixer group, toolbar and gate controls.
- `project-xml` covers empty Track captions in associated channel lists.
- `csd-generation` covers inclusion of incoming sends under a muted solo.

## Impact

Extends the portable projection and edit API and the GPUI panel. Preserve existing XML and compiled gate locators. The Score mode chooser and live writes are separate work. Use original work in the existing license scopes. No new dependencies or assets are planned.
