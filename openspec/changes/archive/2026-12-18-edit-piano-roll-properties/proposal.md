# Phase 32 core piano roll properties

## Why

A composer can edit notes in a placed roll but cannot change the instrument, event template, tuning frequency or pitch output it generates. Add the core Properties controls before extending scale import and field editing.

## What Changes

Add a Properties tab beside Notes with Instrument ID, Note Template, a readable scale name, Base Frequency, Pitch Generation and Transposition. Make the five value changes reversible. Preserve note identities, overrides and tuning ratios. Respect active input and project drafts. Separate scale replacement, field definitions, per-note controls, audition and local ruler settings.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` exposes the roll settings and accepts a validated update at one placed target.
- `csd-generation` supports a quoted instrument field for generated roll events and bounds substitution size.
- `desktop-workbench` lets composers inspect and edit those settings without leaving the score object editor.

## Impact

Extend native Rust, the existing WASM projection and named operation, JS types and parity fixtures, and the GPUI score panel. Match named instrument substitution in generated piano roll events. XML and host boundaries stay unchanged. Use internal Electron behavior and original code with existing component licenses and notices.
