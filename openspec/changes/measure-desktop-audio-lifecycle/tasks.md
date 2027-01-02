## Implementation

Use the controlled 211b composition and a larger deterministic variant under the 215a protocol. Record results in openspec/specs/rust-development/evidence.md.

- [ ] 1.1 Separate command to compilation, first verified non-silent sample, Stop to retirement and replay onset. Compare repeated runs and retained processes against 214b. Verify physical output only with authorized hardware.
- [x] 1.1a Measure [Stop to observed availability and replay onset](../../specs/rust-development/evidence.md#phase-345-stop-and-replay-diagnostics) on the edited composition with paced null output.
- [x] 1.1b Measure [session admission and first live buffered signal](../../specs/rust-development/phase400-audio.md#play-and-replay) through the GPUI client on Apple silicon. Keep exact compilation acknowledgement, process exit and hardware timing open.
- [ ] 1.2 Measure rendered audio seconds per elapsed second and cancel to cleanup at matched progress. Verify PCM and recovery independently. Publish raw samples, missing stages and errors alongside successful distributions. No timing gates in ordinary CI.
- [x] 1.2a Collect [simulated desktop startup, late cancellation and retry](../../specs/rust-development/evidence.md#phase-354-desktop-render-and-startup) with worker and PCM checks. Keep the 5% and installed boundaries separate.
- [x] 1.2b Trigger [desktop Cancel on the first 5% report](../../specs/rust-development/phase400-audio.md#render-and-retry). Preserve the missed 64-frame pilot and report the one-frame control variant, dispatch progress, cleanup and verified retries separately.
- [x] 1.2c Repeat the [64-frame cancellation study](../../specs/rust-development/phase403-audio.md) on the original and a separate stacked synthesis workload. Preserve all five original misses and report the verified recovery checks independently. Keep controlled original and installed comparisons open.
- [x] 1.2d Compare the [original and prelocated Cancel gestures at 64 frames](../../specs/rust-development/phase406-audio.md). Retain misses, observed worker cancellation, kill attempts and child reaping independently of retry PCM.
- [x] 1.2e Add an opt-in Windows job to preserve raw observations separately from ordinary push checks.
- [x] 1.2f Run the five offline cancellation series on Linux and Windows. [All 345 attempts](../../specs/rust-development/evidence.md#cancellation-follow-up) include the missed windows. The [Phase 417 repeat](../../specs/rust-development/evidence.md#phase-417-hosted-windows-results) retains the Linux and Windows misses in the original series. Matched-progress qualification remains open in 1.2.
- [x] 1.2g Isolate [simulated Cancel dispatch](../../specs/rust-development/evidence.md#phase-424-simulated-cancel-dispatch) with all four executor wait combinations, compare single-update delivery and retain the original studies and safety checks. Record [all Linux and Windows attempts](../../specs/rust-development/evidence.md#linux-and-windows-dispatch-results), including misses.
- [x] 1.2h Validate [reported retry throughput](../../specs/rust-development/evidence.md#retry-throughput-validation) against frames and elapsed time in the cancellation evidence driver, including malformed and inconsistent observations.
- [x] 1.3 Predeclare the onset detector and clock. Use a known non-silent first frame or account for authored silence independently. Keep the exact exchanged composition and separately hashed constant-tempo control distinct. Report paced realtime, accelerated null and offline runs separately.

The [Phase 337 diagnostics](../../specs/rust-development/evidence.md#phase-337-workload-and-audio-diagnostics) cover headless frames and engine-only staging. Keep full app measurements open.

See the [measurement protocol and current results](../../specs/rust-development/evidence.md#phase-215-desktop-measurement-protocol). Run the remaining application comparisons in an isolated account. A userData override alone does not redirect native home discovery.

- [x] 1.4 Repeat the [paced null trial on Linux](../../specs/rust-development/evidence.md#phase-354-linux-stop-and-replay) with the packaged engine and preserve the raw samples.

- [x] 1.5 Repeat the [sustained paced and offline trials](../../specs/rust-development/evidence.md#phase-376-sustained-desktop-workloads) with all playback and cancellation observations and process high-water memory.

- [x] 1.6 Repeat startup, Stop and cancellation with packaged Apple silicon engine and libzmq. Retain all measured and warmup samples. See [Phase 392](../../specs/rust-development/evidence.md#phase-392-installed-and-simulated-workload-results).

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready measure-desktop-audio-lifecycle` before archive.
