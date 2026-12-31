## Context

Csound's named_instr_assign_numbers in Engine/csound_orc_compile.c assigns the first free positive number. Electron's live-orchestra-plan.ts and its sparse test preserve the original position, including an early Mixer. Steven requires the Mixer to run last. With an isolated scheduled instrument 2 we reproduced a full-block delay before the first sample on both stereo channels. The new target is the same onset as instrument 1.

## Decisions

Declare the order through generated instrument addresses. Select the address once from known producers, avoiding unrelated string replacement and authored renumbering. Keep the existing declaration when the static layout establishes the order. A global section that mixes preprocessor definitions or conditions with declarations is conservative. A macro can make a declaration optional, so a numeric Mixer is permitted there even if an individual expansion would leave the existing name in order. Reserve room for the plain names added by managed playback before Csound assigns priority names. Preserve generated always-on and automation order, control bindings and meter taps. Keep original project digests and all comparison gates. Review differences by path and by CSD line before updating any pins. Verify explicitly constructed references with paced null or file output. Arbitrary user Csound defining new external instruments at runtime is outside the Blue-managed assignment graph.

## UI scope

No visible change. Only generated execution order and output timing change.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
