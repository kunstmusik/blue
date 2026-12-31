## Context

[Electron faders](../../../packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerLevelSlider.tsx) preview relative movement and cancel on Escape. [Runtime parameter sync](../../../packages/blue-app/src/main/runtime-parameter-sync.ts) keys pan mode to the channel identity and law and boost to the generation. Rust uses the compiled panner catalog on ordinary stereo playback. Its dynamic routing companion requires panning off. This comparison keeps the two admission paths separate.

## Decisions

1. Reuse [Blue's two-tap fixture](../../../rust/fixtures/live-two-tap.blue) in memory with a sustained 480 Hz tone, 48 kHz sample rate and four stereo meters. Room appears before Delay in the Mixer. Delay feeds Room and is processed first. Check the Room mode writer against its DSP slot and the corresponding readings against stored strip identities.
2. On the routed pass a preview lease begins at the committed level, follows movement, restores on drop and loses authority after a competing edit. Drive the same history and reconciliation boundary as the editor. Compare source, both returns and Master against direct and Send amplitudes before and after cancellation, commitment, mute, history travel and a Master trim. Route the direct output through Delay at the end so an ordinary fallback cannot satisfy the checks.
3. In a separate run with panning enabled, use the ordinary Score writer and fixed routes. Compare Balance, Stereo Pan at default and collapsed width, two laws, Dual Pan, off-center boost during mute, release and an independent return fader. Use correlated stereo inputs so gain sums and peak readings are predictable. Check both Master PCM lanes and all eight meter lanes on each settled window.
4. Manual desktop interaction, automated queue checks, native silent PCM, hardware and visual evidence remain separate. Panning on a dynamically reassigned route, shared panner writers and physical playback remain open. No new mid-pass authority or changed failure handling.

## Constitution and license review

Original Rust tests in the existing GPL-3.0-or-later desktop scope. Existing Blue fixture and source references only. No additional dependencies, platform services, Node requirements, copied external assets, license notices, XML changes or execution grants. Playback uses disposable paced silent captures under the existing host guard. No visual change.

## UI scope

No visible change. The cases observe existing channel controls, meter readings and playback through the test harness.
