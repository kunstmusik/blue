## Why

A project editor can paste one effect or Send. Repeating those commands to insert a chain can reverse its order, partially change a project on failure and leave several Undo steps. Phase 305b needs a single validated project edit before live delivery or a desktop gesture can rely on it.

## What Changes

- Accept ordered, nonempty groups of project effect and Send transfers on one Mixer tap through the existing Rust, WASM and JavaScript edit contracts.
- Apply destination checks, independent identities, authorization and automation rules to every member. Commit or reject the group together and reverse it in one history action.
- Preserve single-item commands and XML. Defer desktop clipboard interaction and measured engine adoption to separate Phase 305 changes.

## Capabilities

### Modified Capabilities

- `project-editing` — Atomic ordered Mixer entry paste and exact replay.

## Impact

Portable blue-data Mixer operations, identity allocation, retained history, edit classification, JS types and existing WASM tests. No new desktop command, OS clipboard access, library payload, engine protocol, runtime admission or dependency.
