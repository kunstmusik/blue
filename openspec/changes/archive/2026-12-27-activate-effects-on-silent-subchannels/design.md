## Context

At 1f019e024 compare Electron `packages/blue-app/src/main/live-mixer-reconciliation.test.ts` lines 216–245 for first activation and later bypass. Historical `specs/130-live-mixer-effects/spec.md` lines 31 and 59 call out disabled placement and a previously silent strip. Use the Duplicate and Enable actions in `packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx` and the Add Send target chooser. Earlier `engine/live/mixer/tests/cold_inserts.rs` cases simulate activation after refusal. The occupied Score gestures and the host Send ramp tests do not measure a delay's first input on a silent Subchannel.

## Decisions

1. In `apps/blue-gpui/src/workbench/mixer_test/live_delay/silent.rs`, prepare and reopen the existing study through typed setup. Remove the Send and move the qualified Master delay to the silent Subchannel, initially bypassed. Keep the source trim, separate source and Subchannel faders and a direct path to Master. Use separate Pre and Post cases.
2. Simulate the existing Mixer menus. Duplicate the disabled effect, enable only the new sibling, wait for activation and add a unity Send after the source trim. The original stays bypassed. Distinguish the initial placement with unchanged audio from four settled audio publications for activation, first input, bypass and resumption. After each acknowledgement inspect the ordered installed processor keys and switches. Only the trim is installed after disabled duplication. The active copy joins on first enable and remains installed through Send creation, bypass and resumption. Player owns one ordinary Score run. Check bounded waits and the same run token. Revisit the edits through ProjectHistory after playback, including dirty state, key restoration and disk generation on reopen. Compare canonical XML before saving and after reopening because switching two identical delays can sound unchanged.
3. In `live_delay/occupied/reference/silent.rs`, compare every captured stereo frame. The source fader affects the direct path and only the Post Send. Include the Subchannel fader, 5 ms block-stepped Send ramp, 40 ms delay and cross-feedback through release. Check the first Send sample and first echo against dry and unprocessed alternatives. An ordinary test distinguishes a late Send and wrong source tap. The fixed linear Subchannel fader commutes with this delay, so this does not prove a move across that fader.
4. Compare the two 10 ms wet fades with the timing in `rust/crates/blue-host/tests/live_mixer_routing/dynamic/warm/bypass.rs`. The delay advances through the final control block of fade-out, pauses while bypassed, then resumes from retained state. Compare the resumed samples against both a reset line and continuous hidden processing. Hold each state for at least three tap times before the next change. Keep the independent first arrival, first echo, resumed release and final silence checks on each uninterrupted pass.
5. Keep unsupported layouts and pending operations under existing admission, cancellation and refusal rules. No expansion of routing eligibility or rapid Undo during retirement. Separate the first-arrival result from hardware behavior, live history and the earlier refusal tests.

## Audio controls

Compare both captured lanes against a deliberately late processor that skips its first 64 samples. The missing input must be distinguishable in the first echo block. Separately render the reopened project from frame zero with fresh delay memory and compare both PCM16 lanes to the final saved arrangement through release. Keep these captures opt-in.

## UI scope

No visible change. Compare the existing controls with Electron `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx`.

No visible change. Exercise existing controls with simulated pointer and keyboard input. No rendering or native interaction claim.

## Constitution and license review

Original GPL-3.0-or-later desktop tests and documentation reuse the existing Blue fixture and helpers within their license scope. Electron supplies behavior only. Preserve notices, dependency inventories and distribution terms. No new runtime, build or packaging dependencies, imported assets, native services, Node requirements or helper responsibilities. Use canonical XML, typed history and opt-in private engine playback with file capture. No devices, scripts or additional grants.
