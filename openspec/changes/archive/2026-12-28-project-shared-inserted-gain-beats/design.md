## Context

Electron distinguishes automation clocks in specs/130-live-mixer-effects and the live Mixer playback integration tests. The native shared session evaluates controls on the current project beat. Existing Rust shared Send automation carries beats. Ordinary inserted gains use a curve in seconds relative to the render cut.

## Decisions

Reuse the prepared shared launcher's identity, route catalog and control checks. Initially qualify a single enabled one-knob gain in Master Post on a matching empty shared processor graph with unchanged routing. Require a continuous linear line with strictly increasing authored beats starting at zero and inactive resolution. Isolate the new proposal from ordinary publication, manual control, preview and point edits. Preserve the exact beat coordinates at non-unit tempo. Prepare only. Host delivery, stereo proof, session lifecycle and desktop admission are later steps.

## Risks and verification

Numerically identical curves cannot establish clock ownership. Try foreign plans, fallback profiles, changed topology, controller identity and cross-clock reuse. Check insertion, history and restoration against the same prepared graph. Keep shared support disabled outside this narrow model path. The rollback removes this proposal without altering existing playback.

## UI scope

No visible change. No desktop feature is claimed.

## Constitution and license review

Original Rust within existing license scopes. Existing test material, no new dependency, Node service, platform integration or execution grant.
