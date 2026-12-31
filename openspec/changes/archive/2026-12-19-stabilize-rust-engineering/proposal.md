# Phase 65.5 — Rust engineering stabilization

## Why

The Mixer now has independent effect drafts, reversible edits, linked Score headers and measured playback. Before adding automation writers, contributors need a reproducible build without Electron, predictable draft and redraw behavior, and evidence of which effect copies cost time or memory.

## What Changes

- Establish a clean source export that builds and tests the two Rust workspaces and stages the macOS app with a supplied engine. Keep full-checkout TypeScript, WASM, example, audio and visual comparisons.
- Align toolchain selection and desktop checks. Make test fixtures Rust-owned and package optional Java independently for both hosts.
- Update the three agent guides. Define where to validate, publish and derive projections. Consolidate draft decisions and panel setup while preserving each editor’s behavior.
- **Run an actual effects experiment.** Compare today’s boxed values with a shared immutable representation for the active effect and private history records. Measure forward edits separately from replay, retained memory and whole-document draft costs. Publish the decision even if the prototype is discarded.

## Capabilities

### Modified Capabilities

- `rust-development` adds an isolated export check, consistent tool selection and evidence requirements for changes to edit ownership.

## Impact

Targets Rust contributors, desktop maintainers and CI. Application behavior, project files, external execution grants, public Rust/WASM/JS operations, engine protocol and Electron release defaults stay compatible. The project editing and desktop contracts remain regression criteria. Score automation follows this work.

Keep the Electron tree and its live comparison inputs in place. No new dependencies or redistribution are proposed. Preserve the GPL application and Rust scopes, existing helper and third-party terms and per-fixture provenance.
