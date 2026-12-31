## Implementation

- [x] 1.1 Own legacy discovery, review and result reporting by folder and order it after recovery prompts.
- [x] 1.2 Use locked, identifiable Rust temporary snapshots for one-shot playback and offline renders. Check opt-out, changed files, normal teardown, competing sessions and interrupted work.
- [x] 1.3 Test bounded discovery, stale replies, links, changed identities, refused writes and partial outcomes on disposable files.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the surrounding window. Check explicit default, paths and prompt sequencing in simulated windows. Record unavailable native dialog appearance separately.
