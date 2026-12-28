## Context

Electron packages/blue-app/src/main/engine-bridge.ts prepares lane definitions before a Mixer revision and live-mixer-reconciliation.ts retains their owners. Rust already projects compiled automation and dynamic Sends. Neither a manual numeric port nor an existing Send is a valid stand-in for a new effect.

## Goals and limits

Project the freshly authored owner, exact knob identity and ordinary Score curve without making it writable by the manual path. Start with one enabled stereo multiply, one eligible continuous linear curve, no startup effects and an eligible site. Decline ambiguous, stale, compiled, shared, unsupported or out-of-range inputs. Keep pair, stepped and reassign cases separate.

## Decisions

Reuse the existing qualified gain template, transfer model, binding checks and pass projection. Derive the proposed definition from the running pass and a matching current document. Do not manufacture a host slot or authorize playback in this phase. Test against a fresh compiled reference for a matching Score clock, including nonzero start and tempo variation. Exercise Undo and owner replacement. Unqualified playback remains on the existing deferred path. Reverting the projection must not change publication.

## Verification and risks

Inspect the resulting owner, parameter, curve and placement, including identity changes on transfer. Challenge rejected target and clock combinations, stale manual access and unsafe fallback. A later host increment must prove atomic first-block adoption, reclamation and measured sound before enabling this capability.

## UI scope

No visible change. This verifies a portable proposal. Desktop behavior remains unchanged.

## Constitution and license review

Original Rust and tests using existing Blue fixtures in the GPL-3.0-or-later workspace. No new runtime, build or packaging dependencies, Node use, licensing obligations or platform services.
