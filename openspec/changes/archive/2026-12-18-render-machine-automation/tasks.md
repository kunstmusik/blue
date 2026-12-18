## 1. Portable compiler

- [x] 1.1 Place private Audio Machine controls over the audible span in score/render.rs and the instrument model. Test clipped and invalid intervals, fixed values, reuse and unchanged XML.
- [x] 1.2 Resolve local opcodes and control indices with the current arrangement in opcode.rs, csd.rs and playback. Test unavailable profiles, collisions and repeated generation.

## 2. Compatibility and validation

- [x] 2.1 Add TypeScript comparisons for automated private placements and local opcodes, cover migrated Sound, and update the separate no-host generation check.
- [x] 2.2 Run pnpm rust:verify, trusted offline rendering, pnpm rust:ui:test, shared workspace and OpenSpec checks. Record results, licensing and intentional limits. Resolve adversarial review findings before committing.
