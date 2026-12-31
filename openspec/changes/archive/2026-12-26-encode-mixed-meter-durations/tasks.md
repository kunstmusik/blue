## Implementation

- [x] 1.1 Reproduce a three-beat span at beat 3.75 with 3/4 then 7/8 and compare a 4/4 onset control.
- [x] 1.2 Follow the exact onset with first-meter encoding before retaining an unchanged value. Check duration and repeat, mixed Track content, cue positions, canonical reload, inverse replay and refusal of fractional-tick loss.
- [x] 1.3 Compare meter changes from 3/4 and 6/8 with the live TypeScript reference on native, Node WASM and Chromium WASM.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, the desktop checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original tests and implementation, no changes to manifests, notices, bundled assets or helper scope.
- [x] 2.3 Review — Obtain independent review of the fallback, precision, positive control, script behavior and rollback. Resolve findings.
- [x] 2.4 Evidence — Record tested cases and limits in `openspec/specs/project-editing/evidence.md`, update inventory and roadmap, run `pnpm spec:ready encode-mixed-meter-durations` before archiving.
