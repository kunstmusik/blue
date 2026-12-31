## Context

A performance needs to move individual Tracks between Score and Clips on one clock. Follow `specs/129-shared-score-clips-playback/spec.md`.

## Goals / Non-Goals

Launch over a playing Score and return to Score at the running position. Support starting from Clips and joining the Score on the same owner. Verify cancellation, replay and explicit failure. Keep library storage, unrelated editors and the native engine protocol unchanged.

## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` at `afeaa6529`, especially the Score selector and Track return actions. Compare Electron and GPUI screenshots at 1200×768 at 100% and 900×650 at 120% zoom. Check focus, overflow and cancelled actions.

## Decisions

Use the same compiled revision for eligible fixed synth events and Clips. Apply commands through the existing shared transport and require native proof of active sources. Preserve ordinary playback for unsupported graphs before publication. Distinguish Track Stop from Return and end the session on project Stop.

## Risks / Trade-offs

Commands can outlive a performance. Keep pending feedback separate from confirmed engine state. Check competing commands, stop and replay with the actual engine.

## Constitution and license review

Original Rust and GPUI work within existing GPL-3.0-or-later scopes. Electron and MIT @blue/data serve as behavioral references. No new dependencies, assets, notices or distribution changes. Preserve separate Cargo builds and typed project history.
