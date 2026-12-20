# Phase 66 — Assign Score automation

## Why

A composer needs to know which knob, fader or send a Score line drives. Blue already saves references on layers and curves on parameters. Rust lacks a single way to resolve them across edits, compilation and playback.

## What Changes

- Give native Rust and WASM the same ordered inventory of owners, parameter domains, exact resolution, automation state, layer references and availability.
- Add typed assignment, movement, removal, clearing, cleanup, selection and color changes. Keep one layer owner, preserve curve data and prevent manual edits from competing with automation.
- Cover Track-owned instruments and BlueX7 automation in separate model, interchange and generation checkpoints. Keep ambiguous and unsupported targets out of the editable set.

## Capabilities

### Modified Capabilities

- `project-editing` adds revision-bound automation targets and reversible changes.
- `project-xml` adds typed Track instrument and BlueX7 automation retention.
- `csd-generation` binds supported parameters to their actual owners across generation profiles.

## Impact

Changes the portable model, additive Rust and JS operations and parity tests. Preserve the existing .blue format, history authority, legacy JS output and Electron defaults. No menu or live playback yet. Use original Rust in the existing GPL scope with the live TypeScript package as the behavioral reference. No new dependencies or assets are proposed.
