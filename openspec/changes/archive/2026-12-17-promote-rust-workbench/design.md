## Context

Phase 5.5 establishes the development default. The original Java application remains the behavioral authority. TypeScript supplies live comparisons. A release switch requires separate evidence and approval.

## Decisions

- Keep `rust/` and `apps/blue-gpui/` as separate Cargo builds with checked-in lockfiles. Native desktop dependencies and desktop rebuilds stay out of the portable edit loop. GPUI consumes Blue data by path. It plays CSD through the existing engine and does not invoke the TypeScript CLI.
- Preserve shipped package paths and the earlier numbered specs. Example assets, GPL/MIT notices, the BlueX7 orchestra, theme checks and Java compatibility research still depend on them. Retire Spec Kit commands, templates and duplicate Rust phase notes. Move governing rules to `openspec/constitution.md` and preserve decisions and measurements alongside their current capability.
- Use a pinned local OpenSpec CLI, project-scoped skills and strict validation of current, active and archived work. Retain separate OpenSpec changes for project timing, score editing and zoom.
- Compare both original and TypeScript-normalized project input but keep original acceptance as the compatibility measure. Test semantics separately through the focused three-target suite. The inventory records exceptions explicitly and never enables saving or playback for a failed load.

## Constitution and license review

The design preserves model ownership, atomic diagnostics, opt-in runtime execution, history, paths and separate speed checks. No Java or example code was copied. Existing Rust and desktop notices retain source revisions. OpenSpec 2.4.1 project skills are MIT with license in `.agents/skills/OpenSpec-MIT.txt`. Playwright 1.63.0 is an Apache-2.0 development dependency. Neither enters the application bundle. Keep release checks and original fallback files intact.

## Risks and recovery

Old numbered specifications can name retired tooling. Treat their commands as historical and use the current guides. During migration use a copy for opt-in editing. Reopen the original in Electron for unsupported projects. Keep local engine, desktop and benchmarking checks separate from portable CI.
