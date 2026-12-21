## Context

The Generic-only profile prevents a fixed BlueSynthBuilder from adopting an edited instrument body during scheduled playback.

## Goals / Non-Goals

Admit a stable numeric BlueSynthBuilder with fixed scalar controls to scheduled instrument body replacement. Test unchanged held audio, next attack, stale identity, dependency refusal and recovery with the real engine.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Compare Electron live-orchestra-plan.ts and live-orchestra-publication.ts. Reuse the qualified scheduled Score bank, native validation and revision protocol. Freeze the owner, type, substitutions, control layout, global code, UDOs, tables and routing. Exclude scripts, BlueX7, Track, Clips and parked keyboard replacement. Keep explicit editor Apply behavior a separately verified concern.

## Risks / Trade-offs

Accepted instrument — When only the eligible body changes, held voices continue and new attacks use the new body.

Changed dependency — When the startup control or global dependencies change, body publication is refused without replacing the running voice.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
