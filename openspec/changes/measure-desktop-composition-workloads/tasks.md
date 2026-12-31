## Implementation

Extend the measurement protocol alongside rust/model-measure.mjs in openspec/specs/rust-development/evidence.md with a separate opt-in desktop procedure.

- [ ] 1.1 Predeclare warmups, repetitions and cold versus warm conditions. Measure launch to interactive, project open to populated Score and save. Record memory baseline, peak and retained after close.
- [ ] 1.2 Measure dense timeline pan, selection and drag, Piano Roll note editing and nested BSB interaction to presented frame. Compare fixed edit, undo and redo sequences with retained history memory. Validate resulting project state outside timing.
- [ ] 1.3 Retain raw samples, distributions, failures and measurement limits. Keep deterministic workload checks in ordinary tests and all timing opt-in. Revisit sharing only if measured retention warrants it.
- [x] 1.4 Make manual performance CI start with the six Rust headless probes, require complete results and retain the optional reference suites. Test workflow selection and the output checks independently of elapsed time.

The [Phase 337 diagnostics](../../specs/rust-development/evidence.md#phase-337-workload-and-audio-diagnostics) cover headless frames and engine-only staging. Keep full app measurements open.

See the [measurement protocol and current results](../../specs/rust-development/evidence.md#phase-215-desktop-measurement-protocol). Run the remaining application comparisons in an isolated account. A userData override alone does not redirect native home discovery.

- [x] 1.5 Collect [Linux diagnostics](../../specs/rust-development/evidence.md#phase-355-linux-composition-diagnostics) for all six probes and review the raw samples independently.

- [x] 1.6 Compare optimized dense Score edits and history in both run orders and retain [paired samples](../../specs/desktop-workbench/evidence.md#phase-358b-dense-score-controls). Keep installed presentation and retention measurements separate.

- [x] 1.7 Compare the [optimized headless Score workload](../../specs/rust-development/evidence.md#phase-358e-optimized-score-comparison) on Linux and Windows with identical pinned revisions, both run orders and complete raw sample checks. Record timing limits and preserve the existing manual debug workflow.

- [x] 1.8 Isolate the [Windows Generated CSD result](../../specs/rust-development/evidence.md#phase-358g-windows-generated-csd-isolation) with and without preceding Score edits. Repeat tapePiece independently, retain raw observations and review the component timings before considering runtime changes.

- [x] 1.9 Measure [five fresh Linux package launches](../../specs/rust-development/evidence.md#phase-355-fresh-packaged-linux-sessions) with edits, save and retained process RSS. Keep presented frames and paired comparisons open.

- [x] 1.10 Exercise immediate Undo and immediate Save with fresh Blue profiles and isolated pairs of cold and reused Mesa caches. Verify executable and save checks, private framebuffer and CPU sampling, failure retention and cache cleanup. Retain the uninstrumented workload and rollback supervisor.
- [ ] 1.11 Repeat with native graphics and attribute any remaining queue delay before changing product behavior.

- [x] 1.12 Run the [sustained packaged Linux workload](../../../scripts/performance/linux-packaged-sustained.py) for three fresh sessions. Check 20 edit cycles and 39 saved XML states per session, retain failures and compare sampled opening, peak and post-close RSS. Verify simulation with `python3 -B -m unittest scripts/performance/test_linux_packaged_sustained.py`.

- [x] 1.13 Require deterministic Linux package driver test discovery in the ordinary Ubuntu parity job. Verify that dropping, skipping or ignoring failures from that step fails workflow validation. Keep measured workloads opt-in.

- [x] 1.14 Record installed Linux cache pairs, sustained saves and three serial GPUI editor probes with model checks outside timing. See [Phase 392](../../specs/rust-development/evidence.md#phase-392-installed-and-simulated-workload-results).
- [x] 1.15 Repeat the [installed Linux workload with beta.8](../../specs/rust-development/evidence.md#phase-422-installed-beta-workload), retaining all cache pairs and three sustained sessions. Keep native display and paired application qualification separate.
- [x] 1.16 Separate first title, populated Score, marker, Undo and Redo observations in the [installed first-edit driver](../../../scripts/performance/linux-packaged-first-edit.py). Verify cache isolation, current frame and title checks, saved timing and cleanup with Linux driver test discovery. Record the [measurement protocol](../../specs/rust-development/evidence.md#phase-425-installed-first-edit) and [all 20 beta.8 launches](../../specs/rust-development/evidence.md#installed-linux-measurements).

## Delivery

- [x] 2.1 Checks — Run `node scripts/check-electron-parity.mjs`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready measure-desktop-composition-workloads` before archive.
