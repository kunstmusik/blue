# Phase 63 — Optional meter generation

## Context

The model already retains enableMeters and meterProfile. `rust/crates/blue-data/src/project/csd.rs` has Realtime, Disk, Playback and Live paths. `csd/playback.rs` currently returns gates and panners without a meter map, while host compilation drops metadata. The GPUI session consumes a standalone realtime string.

## Goals / Non-Goals

Provide the portable metering option, Csound statements and typed binding result. Leave existing methods as unmetered defaults. Engine reads and painting belong to Phases 64–65.

## UI scope

No visible change. This change produces optional compiler output for playback consumers and leaves existing application views alone.

## Decisions

1. Follow `packages/blue-data/src/blue-data/csd-policy.ts`, `csd-mixer-codegen.ts`, `packages/blue-data/src/mixer/mixer.ts` and `packages/blue-app/src/main/meter-binding.ts`. Keep generation opt-in independently of the stored setting. An enabled mixer and explicit request are both required. Force disk generation off. Preserve existing realtime, disk, playback, Blue Live and runtime-score defaults including absent optional fields.

2. Thread an explicit option through a single compile session, including host-backed standalone project rendering. Return the map with that exact CSD. The desktop needs the current standalone score and initial values plus taps. Avoid silently changing to a profile that requires externally supplied gates, automation or a different score. Check opt-in Playback and Live results against the corresponding TypeScript calls, including existing bindings.

3. Tap each compiled strip after its own processing, pan and output gate, before its signal is forwarded or cleared. Follow the reference block count and sr / 30 window, RMS over samples, sample peak and zero-based output suffixes. Match bm_meter_rms_ and bm_meter_peak_ channel names, source assignments, unique subchannel keys and sub_Master. Preserve all outputs for mono, stereo and multichannel projects.

4. Allocate subchannel keys once in stored order. Match `buildSubChannelMeterKeys`, its 42-byte UTF-8 limit and collision suffixes. Use the same assignment in declarations, bindings and taps even when processing uses dependency order. The TypeScript tap path can allocate a second time after sorting and swap owners for colliding truncated prefixes. Preserve signal ownership in that case and document the narrow parity exception. Return serializable kinds, compiled keys, original source or return indices, display metadata and nchnls. Keep TypeScript object references out of the wire shape. Map through the same compilation snapshot to Phase 57 keys in the host. Never zip a topological processing order with screen order. Reject ambiguous mappings rather than attributing a level to a nearby strip.

## Risks / Trade-offs

For standalone playback compare `buildStandardCSD(project, 'realtime', session, true)` from `csd-policy.ts`. Public `toCSD()` selects the unmetered path. A default-output hash can stay green while opt-in generation is broken. Add distinct native, Node and Chromium comparisons for metered and ordinary projects, disabled mixers, reordered returns, duplicate captions, muted dry paths and parameterized effects. Preserve the reviewed generation manifest unchanged. Check host requests occur once.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and binding scopes. Use the in-tree MIT TypeScript data package as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
