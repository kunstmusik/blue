## Why

When a composer corrects a locally unavailable effect, the Mixer needs to distinguish the original dependent gestures from an unrelated snapshot that happens to compile. Removal already has a proof. Correction needs an earlier stage that keeps the same effect identity.

## What Changes

- Recognize an explicit code correction after a middle paste, cross-strip move and grouped paste.
- Expose the corrected paste and movement as read-only projections for separate qualification before the final document.
- Preserve the existing removal path. Leave receipt and playback policy with the host.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Prove the ordered projections after an in-place correction.

## Impact

Additive Rust API on `PendingMixerDependency` in `blue-data`. No new commands, wire changes, XML changes or dependencies.
