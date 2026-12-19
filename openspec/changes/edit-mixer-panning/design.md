# Phase 59 — Mixer panning

## Context

Rust already serializes a mode, four pan parameters, law and boost. The stereo branch in `project/csd/orchestra/routing/pan.rs` needs the media-aware path from the reference. Reuse Phase 58 interaction guards and Phase 57 keys.

## Goals / Non-Goals

Deliver project panning settings, strip edits and the corresponding media layout behavior across hosts. This phase neither authors automation nor streams edits into a running performance.

## Electron UI reference

Inspected the Electron build from `de8c8f666` against `a4abb4b42` with an isolated profile. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

Use `packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerSettingsDialog.tsx`, `MixerPanSlider.tsx`, `ChannelStrip.tsx` and `packages/blue-app/src/shared/project-editor/snapshot-mixer-orchestra.ts`. In the dark dialog the gear opens project settings. Panning has an Enable checkbox, four law choices and Off-center boost. Enable Meters belongs above it in Phase 65. With panning enabled the mode selector sits between Pre and LEVEL. Balance has one horizontal control, Stereo Pan has P and W, Dual Pan has L and R. The native menu options were checked via the DOM. Keep the small blue handles and captions inside the 88 px strip.

## Required clip playback path

Start by making a simple linked Track clip reach its assigned mixer bus. `project/score/render.rs` currently requires stereo output with Mixer off and writes to outs. An AudioFile sound object does not exercise this path. Use `packages/blue-data/src/score/audio/playback-instrument-orc.ts` and `blue-data/csd-mixer-codegen.ts` to check source routing, mono upmix at 1/√2 per stereo leg and exactly one matching compensation at mono pan. Exercise mono project output without a stereo law. Retain diagnostics for unavailable assets, unsupported file layouts, processing, fades, excerpts or looping. No generalized clip editor is required.

Accept an explicit project-scoped `--audio-root PATH` on desktop launch, reusing the existing `blue_host::Options` capability and worker. Current `can_toggle_playback` and the snapshot path only account for ordinary CSD and Java. Support audio-only preparation on explicit Play without enabling Java, scripting or global access. Observe metadata only under that grant, independently of script execution. Treat paths and grants as transient. Invalidate pending work on Save As and never grant access to a new directory implicitly.

## Decisions

1. Use the existing project fields and `packages/blue-data/src/score/audio/audio-layout.ts` as the common classification rule for presentation and generation. Only a linked track containing exclusively verified mono clips with no enabled stereo-generating effect is eligible for Mono Pan. Inspect both chains. Mixed, unknown, unlinked, Orchestra, return and Master strips retain stereo controls. Apply stereo law only where the output layout supports it.

2. Source observations come from the host. Reuse audio-channel requests in `project/score/render/render_host.rs` where applicable. Give UI and compile consumers a consistent typed layout input. Preserve source spelling, resolve paths in the host, and drop stale observations after a revision, Save As, media change, cancellation or close. No disk probes from render, project hydration or the WASM core. Retain existing errors for an unavailable render source.

3. Support laws 0, −3, −4.5 and −6 dB and independent boost. Balance ignores the pan law. Stereo position and Balance share a stored position, default 0.5. Width defaults to 1. Effective side positions are p ± w × min(p, 1 − p). Narrowing near endpoints never writes the effective width back. Dual defaults to 0 and 1 and permits crossing. Match the reference reset, signed labels and 0.01 control steps.

4. Keep underlying fractions in [0, 1]. Preserve inactive values through mode changes and disablement. Use one reversible operation per accepted gesture or setting. Reject manual writes to automated parameters as in Phase 58. Gate delayed layout and pointer completions with the active document, strip, revision and frame.

## Risks / Trade-offs

Applying mono law twice can sound plausible at center. Check an isolated side, center/endpoints, sum without limiting, full and zero width, swaps, boost, mono output, mixed media and enabled versus bypassed effects. Use Electron’s mono-clip integration tests and TypeScript CSD as independent references.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
