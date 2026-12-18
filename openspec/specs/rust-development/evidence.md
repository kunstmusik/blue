# Rust development evidence

## Rust editing and desktop review

On 2026-12-18 the review of `8a9571755` was checked against `9073705b5`. The [Rust](../../../rust/AGENTS.md) and [desktop](../../../apps/blue-gpui/AGENTS.md) instructions and [delivery guide](../../delivery.md) now identify where each decision belongs and how to test it. Ordinary module directories replaced 27 path overrides. The isolated layout change passed 175 desktop tests.

Independent review exposed positional [text edits](../project-editing/evidence.md#typed-command-rejection-and-history), misclassified foreign history records, a lost disk refresh on recent-list failure, blocking shutdown and late prompts targeting replacement windows. The fixes and focused regressions are part of the [integrated workbench checks](../desktop-workbench/evidence.md#workbench-lifecycle-and-recent-publication).

- `pnpm rust:verify` passed with live TypeScript comparisons across native Rust, Node WASM and Chromium WASM. Each passed 321 XML, 196 CSD, 195 playback and Blue Live pairs, 30 runtime pairs, 114 standalone resources and 14 host CSD comparisons. All 134 example paths (77 distinct originals) loaded before and after canonical reload. Portable generation stayed at 27 of 77 distinct projects (46 paths).
- `pnpm rust:ui:test` passed 190 tests with three opt-in tests skipped. Formatting, locked Clippy with warnings denied both with and without `zoom-probe`, the locked build, macOS bundle and packaged notice checks passed. The offline repeat and stop test passed separately with silent Csound.
- `pnpm test`, `pnpm lint`, `pnpm test:governance` and `pnpm spec:check` passed. Lint reported 127 warnings and no errors. `pnpm rust:licenses` matched 34 portable and 871 GPUI declarations. This is original GPL-3.0-or-later work in the existing component scopes. No new dependencies, bundled material or distribution changes.

## Phase 20.5 development workflow

On 2026-12-18 the [delivery workflow](../../delivery.md) and [roadmap](../../roadmap.md) were checked against the Rust checkout at `8a9571755` plus the Phase 20.5 changes. The [ownership map](../../../docs/modularization.md#rust-and-gpui-ownership) identifies the document, history, project session, publication and playback boundaries. Standing guidance names responsibilities and verification independently of the assistant used.

- **Workflow** — `pnpm spec:check` passed 8 current and active items and 24 archived changes. `pnpm spec:ready add-app-zoom` refused to close the pending keyboard, display and latency work. The checker reads delivery fields from prose and uses the pinned OpenSpec CLI for completion counts. The CLI counts task lines even inside fenced examples and comments. Reviewers still verify actual command results, matched captures and license decisions.
- **Reproduction** — A clean source export with the phase changes passed strict validation, all 11 governance tests, offline Cargo metadata checks and notice staging. In the disposable export, `pnpm spec:ready standardize-rust-development` accepted the completed change when restored to the active directory and rejected it after a `[~]` task was added. Replacing the portable workspace license with `NOASSERTION OR UNKNOWN` blocked both checking and printing the inventory.
- **Licensing** — Principle VI matches the Electron constitution at `d88265794e`. `CARGO_NET_OFFLINE=true pnpm rust:licenses` matched 34 portable and 871 GPUI package declarations. Both `--print` outputs matched their inventories byte for byte. The Lucide and Feather, Tree-sitter and Csound grammar notices matched the [locked sources](../../../apps/blue-gpui/README.md#provenance). The tools and guidance are original work under the repository default. Local metadata and notice verification do not settle the [remaining release review](../../../LICENSING.md#rust-dependency-and-bundle-review).
- **Packaging** — Both shell scripts passed `sh -n`. The rebuilt unsigned macOS app contained all 20 required files. `notices.sh check` compared them byte for byte with their sources. Tests rejected damaged and missing copies. `pnpm rust:ui:test` passed 175 tests with 3 ignored. Desktop formatting, both Clippy configurations and the locked build passed.
- **Independent review** — Fixed discrepancies with OpenSpec task counts, weak Electron source and capture checks, skipped checks under symlinked paths and unidentified terms in compound license declarations. Clarified fresh installation, tooling-only changes, Java opt-in and project opening modes. The initial self-review also added foldhash and BlueX7 provenance to the bundle.
- **JS editing example** — With the [two-phrase fixture](../../../rust/crates/blue-data/tests/targets.blue), applying a legacy `edit()` inverse after deleting the first phrase overwrote the next phrase. The [updated example](../../../rust/js/README.md#open-a-document) uses revision-bound `applyPatch()`. Verified title edit, undo, redo, save and disk CSD with the existing Node WASM build. A stale patch after deletion was rejected and the other phrase survived unchanged. All 17 wrapper tests passed. The legacy API is unchanged.
- **Regression checks** — `pnpm test`, `pnpm lint` and `git diff --check` passed. An initial Electron SQLite timeout passed in isolation and on subsequent full runs with the original timeout. This phase changed development tooling and local packaging. Full native and WASM parity, visual captures, device audio and performance measurements were outside this check.

## Historical measurements

These are historical measurements from the initial port. The current verification command also scans the example collection. Repeat measurements with equivalent workloads before making new comparisons.

## WASM size and startup

After the parity build, run `pnpm --dir rust/parity run measure` for a local diagnostic. The first table records the Phase 1 timing-only build on Apple Silicon with rustc 1.91.0, Node 26.13.1 and Chromium headless shell 153.

| Host     | Uncompressed WASM | Initialization | Mean call |
| -------- | ----------------: | -------------: | --------: |
| Node     |     133,397 bytes |        0.81 ms |   0.80 µs |
| Chromium |     133,397 bytes |        4.60 ms |   0.77 µs |

The Phase 2 build adds the project reader, writer and bindings. The call measurement still exercises a timing conversion.

| Host     | Uncompressed WASM | Initialization | Mean call |
| -------- | ----------------: | -------------: | --------: |
| Node     |     335,412 bytes |        2.29 ms |   0.70 µs |
| Chromium |     335,412 bytes |       11.50 ms |   0.75 µs |

The combined Phase 3 module measured **399,039 bytes** uncompressed on both targets. The Phase 4 build measured **1,012,696 bytes** per target.

Initialization includes JS module loading and WASM instantiation. Chromium serves assets through Playwright's in-memory routes. Each call takes a prebuilt JSON string and returns a JSON string in a reused context. The sample uses 1,000 warmups followed by 10,000 calls. Startup excludes process launch. These numbers are environment-specific observations with no CI thresholds.

## Measurements and decisions

Recorded on 2026-12-17 in the uncommitted `codex/rust-gpui` checkout based on `d88265794`, Apple M3 Pro arm64, macOS 27.0.1, Node 26.13.1 and rustup Rust 1.91.0. These are local development diagnostics. Dependencies, the WASM target, the binding generator and Chromium were already installed. Installation time is excluded. The machine had limited free disk space. There is no CI speed threshold or controlled desktop acceptance claim.

### Warm complete verification

The portable comparison held the Phase 4 models and fixture set constant. Both ran formatting, native and WASM Clippy, tests, both TypeScript targets, optimized bindings and all three differential hosts. The earlier run invoked five commands separately, ending with `pnpm --dir rust/parity test`. The new entry point also checked selection and cache behavior. One warmup and three measured runs in seconds give the following medians.

| Workload                                                         |   Median | Evidence                                  |
| ---------------------------------------------------------------- | -------: | ----------------------------------------- |
| Original Phase 4 commands                                        | 11.572 s | [Before](before.json)                     |
| Phase 4 model with development changes                           |  7.875 s | [After](after.json)                       |
| Final Phase 5 workspace, hosts, declarations and consumer checks |  8.769 s | [Full run](../host-execution/verify.json) |

The comparable median fell by **3.697 seconds (about 32%)**. Warm reference validation typically took about 0.08 seconds. The original parity command rebuilt TypeScript on every invocation. Full verification continues to compute expectations from live TypeScript. The final row used the benchmark's direct Node entry point, with one warmup and three measurements. Its workload includes additional behavior, so use the first two rows for the tooling comparison.

### Focused edits

Run `pnpm rust:benchmark` with no competing builds. The [raw series](edits.json) records the equivalent MIDI validation edit, three warmups and twenty measured runs per workload. Each workload starts in its own copy with an empty local target. The first warmup below includes building with installed dependencies. The warm statistics include the Node command, Cargo, requested binding generation and comparisons, excluding pnpm launch and scratch-copy setup.

| Phase 4 workload                         | Empty target, one run | Warm median | Warm p95 | Proposed warm target |
| ---------------------------------------- | --------------------: | ----------: | -------: | -------------------: |
| Data check                               |                3.24 s |     0.246 s |  0.255 s |                  1 s |
| Native project4 tests                    |                4.51 s |     0.828 s |  0.883 s |                  2 s |
| Native MIDI comparison                   |                7.31 s |     1.198 s |  1.234 s |                  3 s |
| Development WASM MIDI comparison in Node |                7.70 s |     1.125 s |  1.198 s |                  5 s |

These focused commands were added in this phase. The selected MIDI run compares five projects plus three prerequisites. Full verification repeats that selection with identical ID prefixes and compares its Node results with the relevant full-run results. Invalid filters and empty selections fail. The other targets retain their independent comparisons with TypeScript.

Two shorter follow-up probes used the Phase 5 sources with `--scenario wasm --warmups 2 --rounds 5`. The median was [1.400 seconds at level 0](opt0.json) and [1.449 seconds at level 1](opt1.json) using `CARGO_PROFILE_WASM_DEV_OPT_LEVEL`. Level 1 reduced execution time but did not recover the extra compile cost on this selection. Retain unoptimized incremental development WASM with debug information off. The release profile is unchanged.

### GPUI

An isolated copy of the pre-promotion GPUI app used the existing dependency build, Homebrew Cargo 1.100.1, offline locked builds, debug information off and an alternate executable name. Each series discarded one warmup and alternated the window title or the MIDI validation expression for three timed edits. Only the UI crate rebuilt for title edits. The data edit rebuilt the library and consumer. The last edit in each series also launched the built-in sample without playback and measured process launch through the first GPUI frame callback. The probe closed automatically. An earlier two-frame probe timed out and was discarded before collecting these series.

| Incremental setting               | UI rebuild median | Data and UI rebuild median | Last UI edit through first frame | Last data edit through first frame |
| --------------------------------- | ----------------: | -------------------------: | -------------------------------: | ---------------------------------: |
| [Disabled](gpui.json)             |            1.89 s |                     2.87 s |                           3.86 s |                             6.31 s |
| [Both local crates](gpui.json)    |            1.90 s |                     2.28 s |                           3.72 s |                             4.27 s |
| [Data crate only](gpui-data.json) |            1.96 s |                     2.43 s |                           4.00 s |                             4.24 s |

Enabled incremental compilation only for the data dependency. Both enabled variants improved data edits. UI-only build times were similar, so the larger editor keeps its existing settings. The **three-second restart goal remains open**. First-frame samples were single observations and did not exercise typing, restoration or playback. A diagnostic watcher is appropriate now. Automatic relaunch and restoring unsaved buffers require separate lifecycle work. Current data checks provide no strong reason to split crates or share writable targets across checkouts.

## Final checks

The [development commands](../../../rust/README.md#development-loop) separate optional shell, engine and measurement work from ordinary correctness checks. Cache tests cover invalidation, missing output, corruption, changed dependency roots, package mode and failed publication. The cache contains compiled reference code only. Parallel agents should coordinate a single writer per target. An interrupted or stale entry can be regenerated without touching application builds. This phase added no third-party source, dependency or serialization changes.

## Workbench promotion

The Phase 5.5 review used the existing Apple Silicon development environment. Both Cargo builds passed formatting, Clippy and locked builds. The GPUI suite passed 19 headless cases including a standalone orchestra, source focus, dock reset, save conflicts, stale drafts and playback invalidation. Two default-device playback tests remained opt-in. The local macOS bundle's executable matched the debug build.

The full three-target suite retained the [project inventory and focused XML results](../project-xml/evidence.md#verification-and-provenance), [CSD checks](../csd-generation/evidence.md#verification) and six host comparisons per target. All 15 offline renders of five trusted projects through Blue Engine matched across TypeScript, native Rust and Node WASM. See the [verification commands](../../../rust/README.md#development-loop) and [offline comparison](../../../rust/README.md#optional-offline-audio-comparison). These results do not establish default-device, interactive display or hosted runner behavior.

## Example inventory

`pnpm rust:corpus` checks the two project trees in native Rust and Node WASM. `pnpm rust:corpus --chromium` and `pnpm rust:verify` also run the browser build with the same inputs. The [Phase 7 inventory](../project-xml/evidence.md#bundled-project-inventory) retired the exception list. Every original and TypeScript re-save must pass. The driver checks the minimum path and unique counts, compares canonical output and diagnostics, and verifies that source bytes remain unchanged. Keep any CSD probes separate from this read-only check.
