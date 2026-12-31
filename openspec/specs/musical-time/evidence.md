# Musical time evidence

The [Rust model](../../../rust/crates/blue-data/src/time/) follows Blue TypeScript at `d88265794` and [Java timing classes](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/time). Java display logic lacks the skipped labels specified by the [TypeScript SMPTE extension](../../../specs/115-smpte-timecode/public-calculation-basis.md). The portable interface adds representability checks where TypeScript setters accept unchecked values. Only beat-positioned tempo points are supported.

The [shared vectors](../../../rust/parity/vectors.mjs) exercise meter changes, indexing, tempo conversion, rounding, invalid inputs and display boundaries against live TypeScript. Compare frame counts and labels exactly on all three targets. The host adapter owns JS lifetime management. Timing calculations require no XML, storage or playback.

Rust uses the repository GPL-3.0-or-later grant. Retain the [MIT notice](../../../rust/LICENSE-blue-data-MIT) for timing adaptations and the [dependency notices](../../../rust/README.md#provenance). Java supplies behavioral evidence only.
