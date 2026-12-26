## Implementation

- [x] 1.1 Reproduce the old two-save failure and compare Java, Rust and TypeScript timing rules.
- [x] 1.2 Exercise both sentinel spellings, repeated saves, project, history and standalone boundaries, and appropriate Rust admission, editing and rendering checks. Test absent and explicitly disabled fixed timing plus refusal of lossy fields on Comment and AudioFile.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, pnpm rust:ui:verify, pnpm test, pnpm lint, pnpm spec:check and git diff --check.
- [x] 2.2 Licensing — Check provenance, unchanged distributions and notices.
- [x] 2.3 Review — Obtain independent adversarial review of data loss, conflicts, history, coverage, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and the migration disposition. Run `pnpm spec:ready retain-explicit-score-timing` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the Zak timing selector, controls, ordinary Scale and retained state, including the constrained layout. Record untested interactions.
