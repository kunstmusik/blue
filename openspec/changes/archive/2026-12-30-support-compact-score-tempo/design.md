## Context

Phase 356 recorded a rejected ordinary Play for the package copy of Tracker. At `1a0534d9c`, `packages/blue-data/src/utilities/csd-render.ts` (getTempoMapFromScoreText) removes just the opcode. Csound import in `packages/blue-data/src/utilities/csd-utility.ts` and legacy Java `blue-core/src/main/java/blue/utility/CSDUtility.java` at `3ca3f405` also removes one character. Electron's `blue-data/csd-policy.ts` requires a separated opcode for playback precedence over an enabled map. Its `score/runtime-score.ts` requires a separate token for scheduled playback.

## Decisions

- In blue-data's csd/playback.rs, accept adjacent numeric fields after the leading t for authored clocks. Keep the existing horizontal separator requirement for the narrower standalone override and scheduled startup checks. Preserve the single numeric table restriction for ordinary engine admission. A general text scan like Electron's could ignore competing statements or directives.
- Require an ASCII digit at the start of every literal in newly accepted compact tables. [Csound 7 Engine/sread.c](https://github.com/csound/csound/blob/bd39645cb79e84bf619dbb2e424c1f79a0ae7ee8/Engine/sread.c#L1449-L1459) sends t through copypflds and getpfld with type 1 (lines 447–449 and 732–737). A leading sign or decimal point can flush the rest of the line, so accepting Electron's broader numeric syntax could put the playhead ahead of the engine. Preserve historical separated-table policy and authored text.
- Transport derives a pass-relative clock when the project map is inactive. Its project ruler remains independent. Engine planning parses the actual emitted statement and uses the validated map's stable ordered points for numeric range, jumps and ramps. Dropping the first whitespace token would discard beat zero in compact input and mis-pair every subsequent field.
- Keep CSD and XML text intact, including on rejection. Continue rejecting competing clocks at engine admission even where raw CSD generation is available. Csound import already extracts a tempo statement and uses the same validator. Retain its point bound, representability checks and project-map conversion.
- No change to scheduling, Clips admission, engine lifecycle, cancellation, script authorization or file ownership. The opt-in desktop test uses the reviewed digest and existing paced null, process retirement and temporary disk checks. Its legacy Blue Live command line remains inactive.

## UI scope

No visible change. Only clock interpretation and test coverage change. Existing transport controls and diagnostics remain in place.

## Constitution and license review

Original implementation and tests within the existing GPL-3.0-or-later Rust and GPUI scope. MIT TypeScript and legacy Java are behavioral references only. The existing example stays in place and is read only for the opt-in workload. No incorporated external source or changed notices, inventory, distribution obligations, runtime, build or packaging dependencies. No new Node requirement or helper responsibility. The portable model owns clock validation before the host receives a plan. No durable mutation or new host service.
