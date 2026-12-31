## Implementation

Use the 211a copies in apps/blue/src/workbench/offline/tests/authoring.rs and the corresponding Electron Render to Disk workflow.

- [x] 1.1 Record the running Electron baseline for exchanged composition audio in design.md before implementation.
- [x] 1.2 Record engine versions and both disk CSDs. Define frame and amplitude tolerances from the sample and control rates and format. Check WAV shape and windows across tempo, automation and Track entry.
- [x] 1.3 Run Play, Stop and replay separately on controlled output. Cancel after progress, check the destination and temporary files, then retry. Record audible checks only with actual listening.
- [x] 1.5 Verify cancellation preserves a pre-existing destination for every compared render path. The exchanged excerpt and GPUI checks passed originally. Electron direct output failed initially, then passed cancellation, cleanup and retry through the same coordinator with a separate real worker fixture. Use disposable files only. Keep the original picker comparison with 2.5.
- [x] 1.4 Attempt the exact exchanged variable-tempo composition first. Record any Electron Play refusal. Pin a separate fixed-tempo control by digest before measuring. Success on that control leaves the original open. Cancel to a disposable sentinel path and check both excerpt staging and direct rendering for partial output, replacement and cleanup.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready compare-exchanged-composition-audio` before archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states. [The exact control passed in disposable profiles](../../specs/desktop-workbench/evidence.md#phase-342-recording-boundaries). Repeat in an isolated OS account. Run `pnpm spec:ready compare-exchanged-composition-audio` once complete.
- [x] 2.5a Verify [packaged Linux cancellation](../../specs/desktop-workbench/evidence.md#phase-352-packaged-linux-recovery) with an independent long sine control, a competing destination and a successful retry. Keep the paired composition comparison separate.
- [x] 2.5b Verify the separate [four bundled return edits](../../specs/csd-generation/evidence.md#phase-420-return-edit-audio) against reviewed reference CSD and per-channel audio. Preserve the isolated account task.
