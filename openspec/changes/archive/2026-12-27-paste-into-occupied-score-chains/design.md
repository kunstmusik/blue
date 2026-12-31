## Context

At ce434249e compare `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` lines 435–565 for selection, copy and paste after the selected row. Compare `packages/blue-app/src/main/live-mixer-history.integration.test.ts` line 391 for grouped history and `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` line 2472 for dependent edits. Those broader cases remain separate.

Phase 271e checks initially empty chains. Phase 303c checks occupied placement through typed commands in `apps/blue-gpui/src/engine/live/mixer/tests/ordered.rs` and captures copied feedback in `rust/crates/blue-host/tests/live_mixer_routing/dynamic/warm/ordered.rs`. The latter moves the saved processor and installs a copy on Master. Here the saved Master stays downstream. The user pastes into a different strip and moves the copy. Recheck the integrated Phase 304 changes before implementation.

## Goals / Non-Goals

Prove one ordinary Score gesture on each tap. Preserve the indexed startup owners, separate live bank, confirmed Send order, Subchannel routing and Master last. Keep shared playback, bound controls, automation, generalized grouping and new definitions outside this increment.

## Decisions

1. In a sibling of `apps/blue-gpui/src/workbench/mixer_test/live_delay/insertion.rs`, parameterize one deterministic saved fixture by Pre or Post. Prepare XML with typed setup, reopen, then use the real menu and keyboard handlers. Feed an asymmetric held source through a nonunity source fader. Start with a saved unbound stereo trim (0.5 left, 0.25 right) followed by a manual half-level Send to a nonunity Subchannel. Sum dry and sent paths into Master Post with the qualified cross-feedback delay from the Phase 303c study. Leave headroom. Distinguish typed setup, simulated commands and actual engine capture in evidence.
2. Copy the saved Master delay and paste after the trim. Require [trim, copy, Send], then move the selected copy up to [copy, trim, Send], down twice to [trim, Send, copy]. Exercise Undo and Redo through the complete sequence after settlement. Check the selection follows the copy on moves, history labels, revision, dirty state, keys, gate and Send amount. Undo to the saved state must be clean. Redo of Paste restores the authored key with empty runtime memory. Save and reload the final order without assuming persistent runtime keys.
3. Keep selection and clipboard validity in `apps/blue-gpui/src/workbench/mixer/clipboard.rs` through draft settlement. Reject stale anchors, documents and revisions before submission. Preserve intentional append when nothing was selected. Reuse `MixerEdit::PasteEffect`, `MoveEntry`, ProjectHistory and the confirmed ordered rows from Phases 303a–f. No route-specific or effect-specific publication branch. Exercise known refusal, stale acknowledgements and stop or replacement at the existing queue seam. A known delivery refusal preserves authored history and the confirmed pass. An uncertain outcome follows existing retirement rules.
4. Use the guarded `Performance` helper in `apps/blue-gpui/src/workbench/mixer_test/live_delay.rs` for paced file capture and adoption frames. Check one audible revision per accepted action on the same Score run. Compare both lanes with independent feedback histories for the retained Master and the copy, starting the copy at its first adoption and resetting only after removal. Use the 48 kHz, 64-frame block and 40 ms delay reference in `rust/crates/blue-host/tests/live_mixer_routing/dynamic/warm.rs`. Apply trim, Send split, fader and summation in the expected sample order, including the delayed cross-channel path. Choose signal and windows that distinguish swapped order, append, restart and inherited memory. Check the onset and continuity around adoption, separate the 10 ms correction from settled comparisons and measure the downstream tail after source release. Do not infer PCM from receipt text.

## Risks / Trade-offs

Constant equal channels or commuting gains can hide the wrong position. Demonstrate that intentionally wrong references fail. Wait for settlement without weakening the rapid Undo guards. Keep hardware and physical pointer evidence separate. If admission fails, isolate the common invariant and obtain model or host coverage before widening support.

## Follow-up

Continue Phase 305 with occupied New and Cancel, library drop, Duplicate and Cut, initially bypassed and silent strips, cross-strip movement and dependent edits after refused insertion, correction or anchor removal. Scope grouped effect and Send paste separately across the typed operation, history and atomic delivery. Compare both taps and one publication per group. Keep rapid Undo during retirement and real capacity exhaustion distinct from settled evidence.

## UI scope

No visible change. Existing Mixer commands and selection affordances drive the tests. No control, layout or rendering change is planned.

## Constitution and license review

Original GPL-3.0-or-later desktop tests and any necessary shared corrections within existing boundaries. Electron supplies behavior only. Preserve existing asset notices, canonical XML, typed ownership, Player cancellation and private engine grants. No new runtime, build or packaging dependencies, Node execution, helper responsibilities, assets or native services. Use only opt-in silent engine fixtures. No scripts or device access.
