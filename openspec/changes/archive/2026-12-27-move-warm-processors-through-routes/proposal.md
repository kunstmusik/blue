## Why

A playing stereo delay cannot currently follow its strip or cross a Send. Restarting its processor destroys the tail that gives the gesture its musical meaning.

## What Changes

- Qualify one existing private Master Post delay during a dynamic stereo pass.
- Resolve its physical tap and slot after routing ownership is known. Retain its processor and state across a move, including across disabled Sends.
- Record materialized placement separately from the Send graph, publish only on confirmation and refuse incompatible transfers.

## Capabilities

### Modified Capabilities

- `csd-generation` — Emit a warm processor once at its active tap.
- `host-execution` — Confirm processor placement with its route lifetime.

## Impact

Rust companion planning, generated Csound and authenticated managed route publication using the existing native capabilities. Desktop activation follows separately.
