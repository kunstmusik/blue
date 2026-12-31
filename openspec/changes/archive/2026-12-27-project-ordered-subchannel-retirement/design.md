## Context

Through 813d513f1, `rust/crates/blue-data/src/project/csd/live_mixer/routing/dynamic/removal.rs` compares a larger graph with its reduction in either direction. Equal cold images suffice for unrelated processors but exclude deleting their home. The preceding shared delay and processor-free routing checks remain separate.

Electron at that revision in `packages/blue-app/src/main/live-routing-parity.integration.test.ts` lines 53–77 and 864–970 uses two sources with manual Post Sends at 0.5, a saved Pre gain of 0.25, then a live independent stereo delay of .005 seconds. It bypasses the gain, removes the strip, undoes removal and enables the gain. Match that ordering on ordinary Score. Electron’s always-on session and later preview and Score edits remain separate checks.

## Goals / Non-Goals

Prove the whole change against acknowledged owners. Preserve Master last, every surviving site and its order. Leave token allocation, settlement, audio and capacity to the host. No broadened shared playback, bound processors or arbitrary Csound.

## Decisions

- In `live_mixer/delay.rs`, qualify an omitted multiplier as unity for exact independent direct input taps in ordinary ordered Score. Keep the parser explicit about lane, duration, finite bounds, rate and block size. Preserve shared admission even where startup and projection call common helpers. Reject a present but malformed multiplier. Stock project text stays intact.
- In `routing/dynamic/cold.rs`, partition the full ordered image by the missing strip key. Compare all retained descriptors, enabled flags, keys, tap, Send offset and relative order to the reduced image. Keep disabled inserts in this comparison even if they have no allocated token. Do not infer ownership from a strip name, slot, definition or ordinal.
- In `routing/dynamic/removal.rs`, reuse the edge reduction and committed control rules. Preserve the removed ordered descriptors and attachment identities in immutable run-local retirement state. Check each restored identity, definition, bypass, site, strip and edge against that state with a fresh incarnation. A simultaneous unrelated edit must fail even if the reduced image would sound the same. Retain the existing dedicated shared path and distinguish an unchanged rack from a changed one.
- Compute detached next owners. Only a matching acknowledgement can make them authoritative. Keep changed-rack publication fenced until the host verifies both directions. In particular, a guard on shrinking graphs alone cannot protect restoration. Keep current model APIs where feasible and test the proof in isolation first if necessary.

## Risks / Trade-offs

An empty list after deletion still belongs to the ordered profile. Dropping its profile may let a gate-only change resurrect old positions. Reject unknown or stale ownership, mismatched graph, feedback, unsafe named writers, active automation and unsupported layouts before adoption. Preserve the last acknowledged image and allow existing safety closures. Discard per-run retirement state on replacement. Undo recovers authored identity independently of playback eligibility.

## UI scope

No visible change. This slice checks playback projection only and introduces no desktop controls.

## Constitution and license review

Original GPL-3.0-or-later Rust within blue-data and the blue-host refusal check. Electron provides behavioral evidence only. No new runtime, build or packaging dependencies, Node helpers, imports, assets, OS interfaces or license inventory changes. Preserve native and WASM portability, existing XML and typed history, and host ownership of I/O and playback.
