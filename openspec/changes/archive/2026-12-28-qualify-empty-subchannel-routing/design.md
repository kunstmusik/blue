## Context

Phase 308a verifies a private filter under ordered routing. Electron's packages/blue-app/src/main/live-mixer-playback.integration.test.ts exercises runtime preparation through the active Mixer. GPUI has more than one startup path. The empty Room in the filter fixture must not by itself preclude ordered processing.

## Decisions

When the ordinary Mixer is empty and all non-Master outputs feed Master, consider the ordered profile even with one Subchannel. Keep Master last, use the existing graph qualification and honor capability fallback. Do not extend this choice to cascaded outputs, active Sends, or shared startup. Exercise the real desktop selector, confirmed placement and removal. Reuse Phase 308a's filter fixture and check the equivalent engine layout with silent stereo capture.

## Risks and verification

Guard existing previews on fixed configurations, fallback, meters, Undo and retention of the Subchannel. Run both positive and negative selection tests. If the profile cannot reproduce the existing routing, keep the current fallback.

## UI scope

No visible change. The existing Mixer controls and transport are used without layout changes.

## Constitution and license review

Original Rust within the existing license scope. No new runtime, build, packaging or Node dependencies. No device, data or permission changes.
