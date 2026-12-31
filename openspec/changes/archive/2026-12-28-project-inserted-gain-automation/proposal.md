## Why

A pasted effect can already contain an active curve. Its new owner has no compiled writer. A fixed value or a new clock starting at Paste would change the intended sound.

## What Changes

- Qualify a single newly inserted stereo gain with one continuous, automated knob against an ordinary Score pass starting with no effects.
- Compute an owner-specific curve using the original seconds clock. Preserve the current runtime refusal until a host can stage and confirm that curve together with its processor.

## Capabilities

### Modified Capabilities

- `csd-generation` — Provide a validated projection for a gain that lacks a compiled writer.

## Impact

Portable Rust model and tests only. No live publication, file format, engine protocol or permission change.
