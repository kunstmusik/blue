## Implementation

- [x] 1.1 Embed a validated Git revision in the desktop build under apps/blue and verify refresh and missing metadata.
- [x] 1.2 Share build details in src/about.rs and src/main.rs, covering ordinary launch and helper output.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, targeted metadata and startup checks, OpenSpec and whitespace validation.
- [x] 2.2 Licensing — Check notices, assets and the optional build-time Git dependency.
- [x] 2.3 Review — Resolve independent review findings, rerun affected checks and verify no new Node or runtime helper responsibilities.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI About windows and record the differences.
