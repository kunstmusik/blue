## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts around line 2871 sets up BSBHSlider and BSBFileSelector. The Rust comparison uses a manual control in the range zero to one. Preserve the closed comparison and its two inert labels.

## Decisions

Reuse slider validation and authored decimal snapping. Require a new incarnation on creation and independent copies and preserve it across a move or a value edit. Include the exact authored step in the private binding. Reject a value that would need snapping at the transport boundary. Keep existing knob behavior, ordinary compiled controls and the two-owner site limits. Compare against the live TypeScript reference, retaining the documented correction to bare Csound filenames.

## Risks and verification

A stale slider can reuse a public ID or target a copied parameter. A pending update must not grant preview authority. Check full and fractional values, off-grid requests, Undo, Redo, replacement, distinct copies, XML and both CSD profiles. Measure the gain ramp and selector switch under silent native playback. Disable slider qualification to roll back while keeping its existing serialized representation.

## UI scope

No visible change. Use existing BSB slider presentation. Report desktop queue and pointer checks separately.

## Constitution and license review

Original Rust and harness code using the existing Mixer study. No additional dependency, external material, file permission, OS service or distribution change.
