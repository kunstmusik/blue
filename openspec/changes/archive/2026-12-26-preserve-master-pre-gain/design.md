## Context

At e93c00773 plus the Master Post writer change, fixed_taps rejects every Master Pre effect. Electron's packages/blue-data/src/mixer/live-mixer-plan.ts separates the two taps and their instance bindings. Rust's fixed companion already copies the stock mixer through the Master fader. Its routed sibling discards the gate bank used by the stock Pre call.

## Goals / Non-Goals

Allow one already compiled manual stereo gain with a live Post rack. Keep Pre topology, additional Pre effects, initial bypass, nonlinear code, private UDOs, mixer panning and dynamic routing outside this admission. Do not broaden execution permissions.

## Decisions

- Use the Post gain grammar and authenticate the existing compiled writer by entry and parameter. Retain the stock Pre opcode call, fader, bypass crossfade, meters and output. A compiled Pre key cannot also enter the Post rack on this pass.
- Reject routed startup and combinations requiring that routing profile, including source Pre Sends. Preserve ordinary stock playback as fallback. A separate Pre processor bank or synthesized control would duplicate ownership.
- The current pass owns its stock controls and gate receipts. An unconfirmed attenuation must not be overtaken by enabling the effect, even after cancelling a preview. Post admission and retirement stay on the existing fixed rack. Preserve rejection, run fencing, stop and replay behavior.

## Risks / Trade-offs

A scalar gain commutes with the fader. Check emitted Pre, fader and Post positions directly, then measure a held unequal stereo tone across changes in level, bypass and noncommuting Post processing. Test rejection and correction without opening the gate early.

## Migration Plan

No migration. Reverting admission restores stock playback. Follow existing managed transport availability and verify macOS, Linux and Windows independently.

## UI scope

No visible change. Use existing Mixer controls and notices. This changes playback eligibility only.

## Constitution and license review

Original GPL-3.0-or-later Rust and tests using existing repository fixtures. MIT TypeScript behavior reference only. No new code provenance, dependency, notice, Node requirement, native service, platform binding or distribution change. Recheck after integration.

## Review of native callers and pending gates

The blue-host startup keeps the original Pre entry key. The host cannot assume every caller used the pass-aware model projection. It checks the key again before allocating or adopting a Post slot. An unacknowledged closing gate must prevent a louder gain even on the next poll. Reuse the bound control limit specific to that owner. The acknowledged bypass or a superseding gate edit releases the limit.
