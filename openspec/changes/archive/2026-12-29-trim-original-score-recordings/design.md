## Decision

At 364c47008, the live TypeScript reference starts diskin2 at the selected source offset plus elapsed entry time. Csound may round the scheduled note end up to a control boundary. Java 3ca3f405 AudioLayer's playback_instrument.orc and blue_fade.udo leave unity gain with no fades. Preserve that legacy path. For authored streamed excerpts only, count output samples from entry to the exclusive duration, rounding the two times independently at project rate. Gate each input before conditioning, fades and routing. Never clear the shared bus or depend on rounded p3. Preserve table readers and the performed reference's adjacent fade and gain expressions.

Keep Rust's independently generated gate and the original Phase 332 evidence. Review the two changed TypeScript disk programs before updating their execution pins. Require both writers' original and edited renders to agree byte for byte, including the final selected tone samples and silent padding. This verifies the exchanged recording, not general scheduling equivalence.

## UI scope

No visible change. This affects generated Csound and silent offline verification only.

## Constitution and license review

Original arithmetic and tests in the existing MIT TypeScript package and GPL-3.0-or-later comparison harness. Java and Rust are behavioral references only. No copied code, new runtime, build or packaging dependencies, Node requirements, helper operations, assets or notice changes. The portable generator performs no I/O. Only reviewed fixtures run in an isolated host directory.
