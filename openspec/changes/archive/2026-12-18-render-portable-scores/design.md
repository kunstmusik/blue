# Design

## Context

Phase 9 covers the three portable families behind thirteen first diagnostics in the no-host generation probe. Java Blue at `3ca3f40579c48a023299a68130d8ab6b9e950974` provides Note, ScoreUtilities, TrackerObject, tracker/Track, AbstractLineObject and LineObject. The live TypeScript reference at `d88265794` supplies formatting and differential fixtures. Reuse the typed XML owners from Phase 7 and the signed note semantics verified in Phase 8.

## Goals and limits

Resolve documented numeric event syntax, expand tracker grids and generate line control events for supported render profiles. Match complete CSD in focused native and WASM comparisons. Keep independent diagnostic limits for unsupported events, startup profiles and missing runtimes. This is not a general Csound interpreter or a tracker editor.

## Decisions

- Parse only bounded numeric syntax with explicit precedence and finite results. Preserve p-field spellings where required, fail malformed inputs atomically and never evaluate arbitrary source in a host language.
- Use the track's own columns, template, step size, OFF state and ties. Apply the shared processors and duration policy after expansion. Bound work and verify timing with synthetic projects.
- Allocate controls and tables on the current render only. Share names and table bodies as the reference does. Respect pre-existing reservations, render clipping and repeated generation. Avoid an incomplete score when an auxiliary voice is unavailable.

## Risks and review

Limit expansion, arithmetic nesting and invalid numeric cases. Inspect overlapping diagnostics before claiming a project is playable. No runtime opt-in, editor mutation, XML migration or process changes. Keep the current GPL-3.0-or-later Rust and MIT Blue data notices. Use original implementation and existing attributed TypeScript behavior with Java as the behavioral reference. No copied Java code, dependencies or distributed assets.

## Review decisions

Keep signed turnoff targets, Csound macro references in numeric score tails and literal self-target identity until carry completes. Check copied p-fields across a generation. Preserve fractional window starts, bound GEN07 segments, reserve expanded assignment globals and reject unsupported clipped groups before filtering children. Test both playable line controls and history after failed generation in GPUI. The csd-generation capability records the behavioral differences and test results.
