## Implementation

Use the 211a copies in apps/blue-gpui/src/workbench/offline/tests/authoring.rs and the corresponding Electron Render to Disk workflow.

- [ ] 1.1 Record the running Electron baseline for exchanged composition audio in design.md before implementation.
- [ ] 1.2 Record engine versions and both disk CSDs. Define frame and amplitude tolerances from the sample and control rates and format. Check WAV shape and windows across tempo, automation and Track entry.
- [ ] 1.3 Run Play, Stop and replay separately on controlled output. Cancel another render after progress, protect a pre-existing destination, check temporary cleanup and retry successfully. Record audible checks only with actual listening.
- [ ] 1.4 Attempt the exact exchanged variable-tempo composition first. Record any Electron Play refusal. Pin a separate fixed-tempo control by digest before measuring. Success on that control leaves the original open. Cancel to a disposable sentinel path and check both excerpt staging and direct rendering for partial output, replacement and cleanup.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready compare-exchanged-composition-audio` before archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states.
