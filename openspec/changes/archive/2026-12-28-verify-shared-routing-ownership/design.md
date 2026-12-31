## Context

Electron packages/blue-app/src/main/live-routing-parity.integration.test.ts checks nested paths. Rust uses the document’s stable owner keys for edits and a separate running identity for restored strips.

## Decisions

Keep authored strip identities independent of processing order. Reuse the existing graph, gate and meter binding logic and leave Master last. A pending output retarget must invalidate the earlier prepared graph. Preserve stereo manual control and existing effect, automation and capacity checks.

## Risks and verification

Use a grouped Track and a saved Subchannel route. Exercise history, XML reload, fallback to Master, and stale controls. Recheck silent edge rejection and restored meters with guarded playback. Preserve unrelated branches and any direct writer that must stay installed.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.
