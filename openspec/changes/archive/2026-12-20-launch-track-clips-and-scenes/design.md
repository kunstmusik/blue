## Context

A project needs a real playback path from the Clips grid. Follow `specs/127-launcher-controls-feedback/spec.md`.

## Goals / Non-Goals

Launch supported pitched clips or scenes, stop one Track or all Clips, and show pending and applied changes using the negotiated shared engine. Respect quantization, loop and one-shot behavior. Keep library storage, unrelated editors and the native engine protocol unchanged.

## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` at `afeaa6529`, especially use-clip-playback.ts and clip-launch-feedback.ts. Compare Electron and GPUI screenshots at 1200×768 at 100% and 900×650 at 120% zoom. Check focus, overflow and cancelled actions.

## Decisions

Compile a fixed synth graph from committed data. Keep the one engine owner in Player. Validate revision, run, Track and instance receipts. Keep work off the UI thread. Block unsupported material with a diagnostic and keep existing Score playback available.

## Risks / Trade-offs

Commands can outlive a performance. Keep pending feedback separate from confirmed engine state. Check competing commands, stop and replay with the actual engine.

## Constitution and license review

Original Rust and GPUI work within existing GPL-3.0-or-later scopes. Electron and MIT @blue/data serve as behavioral references. No new dependencies, assets, notices or distribution changes. Preserve separate Cargo builds and typed project history.
