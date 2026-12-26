## 1. Perform the reopened composition

- [ ] 1.1 Desktop test owner — Continue the same Welcome session in `apps/blue-gpui/src/workbench/offline/tests/authoring/controls/performance.rs`. Check Play, Stop, retirement, replay, metering and silent capture.
- [ ] 1.2 Desktop test owner — Exercise Render to Disk, WAV verification, cancellation, competing-file preservation, staging cleanup and successful retry. Confirm the clean owner and saved bytes.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. With the controlled engine environment run `node rust/toolchain.mjs gpui test --locked --features gpui-kit/test-support -- --ignored perform_ui_authored_composition --test-threads=1`. Record platform limits separately.
- [ ] 2.2 Licensing — Confirm original desktop tests and unchanged notices, assets and dependencies.
- [ ] 2.3 Review — Obtain independent adversarial review of input substitutions, device guards, stop/replay, cancellation, file safety and new Node requirements or helper operations. Resolve findings and rerun checks.
- [ ] 2.4 Evidence — Record the recipe, engine versions, measured results and limitations in `openspec/specs/desktop-workbench/evidence.md`, the parity inventory and roadmap. Run `pnpm spec:ready perform-ui-authored-composition` before archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI transport and render states or retain unavailable checks with the next verification step.
