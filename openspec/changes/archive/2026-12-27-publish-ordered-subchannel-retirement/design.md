## Context

Follow `project-ordered-subchannel-retirement` and recheck the Phase 304 and 304a delivery rules. At 9e76715e5 after Phase 304b, `rust/crates/blue-host/src/engine/unix/mixer/routing.rs` infers strip retirement from a change in warm placement. Ordinary ordered racks have no such placement. Their complete routes and proposed rows still need one authority.

Compare `packages/blue-app/src/main/live-routing-parity.integration.test.ts` lines 53–77 and 864–970 at d711deece. Reproduce the audible changes through revision five on ordinary Score. Electron uses always-on playback and checks attenuation later. Qualify the narrower Score path first and measure each change directly. Keep later preview, shared transport, loop refresh and physical device checks separate.

## Goals / Non-Goals

Allow a settled whole-strip change through the existing ordered path. Preserve processor memory on every unaffected owner. Keep Master last. Reject unrelated graph or rack edits. Do not increase the bank, bypass compiler limits or extend shared processor admission.

## Decisions

1. In `routing/transition.rs` verify the affected physical strip and ordered placements using the model’s witnessed change, last acknowledged graph, switches, controls and rack. Require the exact surviving rows, including both incoming Post Sends and unchanged survivor owners. Keep strip transition independent of warm-site presence. Require a fresh incarnation and exact inverse on restore. Validate before spending a token. Preserve guards for compiled faders, refusal, automation, private owners and partial candidates.
2. Reuse `EffectChain`, the common capacity check, `routing/cold.rs` and `routing/rows.rs`. Removing a bypassed startup owner and live delay retires both. Do not reclaim fading positions early. Undo creates a clean enabled delay and records the bypassed gain at its original position. It may have no token until re-enabled. Re-enabling that gain must leave the new delay running unchanged. Never revive a retired startup token or share its memory with another owner.
3. Submit one complete ordered routing revision per accepted action. Keep prospective retirement, row and observation state detached until an exact receipt. Confirm ambiguous delivery only against matching document, run, revision, complete rows and owner state. A mismatched or unprovable outcome follows existing fail-closed recovery. A known rejection leaves the healthy pass unchanged. Never retry a refused edit through a gate or fader write. Invalidate pending work on stop or replacement.
4. Use `rust/crates/blue-host/tests/live_mixer_routing/dynamic/cold.rs` and sibling capture helpers. Drive two distinguishable sustained stereo sources through separate half-level Post Sends and dry paths at 44100 Hz, block 64, with the first source at −6 dB. Measure add delay, bypass gain, remove strip, Undo and enable against adoption frames. Verify dry plus redirected signal after deletion, no deleted echo after correction, fresh delayed onset on restoration and uninterrupted delay on gain enable. At .005 seconds the delay spans 220.5 nominal samples. Calibrate with an independent stock Csound render rather than assuming integer rounding. Use a separate impulse or asymmetric probe to distinguish stale memory and a surviving stateful owner from a restart. Check stable Master ordering and continuity through repeated settled Undo and Redo.

## Risks / Trade-offs

A rapid Undo may overlap a fade. Exercise the existing safe refusal or independently proven admission, and record it separately from settled restoration. Simulated limits do not demonstrate real rack exhaustion. Keep projection-only, simulated receipt, silent PCM and physical evidence distinct. If the native server cannot publish atomically, retain refusal and document the protocol gap before widening admission.

## UI scope

No visible change. The desktop routing worker reconciles committed faders independently of previews and requires a positive rack receipt for retirement or restoration. Existing history and playback actions exercise native delivery without changing menus, commands or rendering.

## Constitution and license review

Original GPL-3.0-or-later host code and tests, with Electron as a behavioral reference. No new runtime, build or packaging dependencies, Node sites, helper expansion, assets, direct OS integrations or inventory changes. Preserve private Blue Engine process ownership, existing grants and cancellation. Silent captures are opt-in. No project scripts, hardware or standalone fallback are required.
