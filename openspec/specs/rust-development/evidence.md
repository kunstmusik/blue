# Rust development evidence

## Native platform review

The [desktop platform inventory](platforms.md) records the `7ccd58da3` source baseline. Reviewed target gates, native imports, OS paths, fallbacks, engine admission, packaging and CI. Self-review traced managed input separately from device discovery and checked platform alternatives for window management, output publication and storage. Independent review found no blocking discrepancies and confirmed all 42 new links and anchors. The inventory clarifies the older Score test profile default and the precise interval for testing a competing instrument replacement on Windows.

Verified generated OpenSpec design, task and apply instructions for `review-native-platform-services`, local links, strict `pnpm spec:check`, scoped formatting and whitespace. Documentation only. No builds, native window, MIDI device or audio tests were run for this inventory.

## Desktop Node dependency boundary

At `c3574234d`, [helper dispatch](https://github.com/kunstmusik/blue/blob/7aabfa0578ec96f98caaf1a60427a3077b64b1d6/rust/libraries/helper.ts) and the [bundle](https://github.com/kunstmusik/blue/blob/7aabfa0578ec96f98caaf1a60427a3077b64b1d6/rust/libraries/build.mjs) share one process for Unified Libraries and Blue Share. [Desktop setup](../../../apps/blue/README.md) describes operation when the helper is missing. The [dependency review](../../delivery.md#review-dependencies) checks responsibility changes even when the executable list is unchanged.

Verified the Node policy appears in generated OpenSpec design, task and apply instructions for `prevent-new-node-dependencies`. Strict `pnpm spec:check`, scoped formatting and whitespace checks passed. Self-review covered a new helper service, a build-only Node requirement and unchanged comparison tooling. Independent review found no blocking issues with the guidance. Automated dependency detection is separate work. These documentation changes add no runtime, build or packaging dependencies.

## Phase 65.5 engineering stabilization

Compared `f4017b047` with the integrated Phase 65.5 sources on an Apple M3 Pro, arm64, Darwin 27.0.0, Node 26.13.1. [Independent build instructions](../../../rust/README.md#standalone-builds) cover pinned installs and cache preparation. The [desktop](../../../apps/blue/AGENTS.md), [portable](../../../rust/AGENTS.md) and [shared](../../../AGENTS.md) guidance now cover editor ownership, deterministic calculations and measured history decisions. No new crate, XML migration, project execution authority or Electron release default.

### Tool selection and development cycle

Before the change, the shell selected Homebrew in both directories, the portable launcher preferred rustup stable, and CI used a floating stable version. Cargo metadata with all locked features found the highest declared minimums of 1.87 for rquickjs and 1.95 for oo7 across all platforms. These are dependency declarations. The builds below verified the actual selected versions on macOS.

| Workspace | rustc and Cargo | rustfmt and Clippy      | Effective binaries on this machine                     | Cargo.lock SHA-256                                                 |
| --------- | --------------- | ----------------------- | ------------------------------------------------------ | ------------------------------------------------------------------ |
| Portable  | 1.91.0          | 1.8.0-stable and 0.1.91 | `~/.rustup/toolchains/stable-aarch64-apple-darwin/bin` | `f68e88d8d19c513b4f852a50e50e698f0a152c6840ca066699913ae58e81ed45` |
| Desktop   | 1.100.1         | 1.11.0 and 0.1.100      | `/opt/homebrew/bin`                                    | `9fd5e3c24a592ca1ef5a948de92a079b00d5eede652d5a54fe0623b122280dc8` |

Both PATH orders resolved the same binaries without changing the global default. The portable compiler includes `wasm32-unknown-unknown`. Used `rust/target/tools/bin/wasm-bindgen` 0.2.130 and an external copy for isolated generation. [CI](../../../.github/workflows/desktop-checks.yml) reads each exact channel and uses the same entry points. The [resolver tests](../../../scripts/rust-toolchain.test.mjs) reject a prerelease, an old compiler, a missing target, a CLI mismatch and build redirection even with a stale binary present. Hosted CI and Windows installers were not run locally.

Diagnostic wall-clock times in milliseconds. Cold is one fresh target with compiler, dependency and OS caches already populated. Warm is median [min–max] of three runs after one warmup unless specified. Other processes ran on this machine. A clean build, an incremental edit and a cold process launch have different costs. The small sample sizes cannot establish a general speedup.

| Workload                                  | Before cold | After cold |            Before warm |             After warm |
| ----------------------------------------- | ----------: | ---------: | ---------------------: | ---------------------: |
| Portable check                            |       6,257 |      6,053 |          764 [738–783] |          838 [837–848] |
| project4 compilation and execution        |      10,063 |      8,398 |    1,453 [1,437–1,468] |    1,550 [1,549–1,588] |
| Development WASM MIDI comparison          |      14,314 |     12,095 |    2,455 [2,406–2,560] |    2,510 [2,510–2,514] |
| project4 compile and link alone           |      23,792 |      9,951 |    1,446 [1,350–1,568] |    1,727 [1,500–1,771] |
| project4 direct executable                |       3,095 |        126 |           141 [83–142] |          142 [132–149] |
| Node binding generation only              |         269 |        319 |          266 [250–269] |          285 [270–287] |
| Desktop build                             |      47,156 |     47,455 |    6,877 [6,497–7,076] |    6,251 [6,004–6,511] |
| Desktop test compile and link after build |      30,638 |     32,173 | 10,718 [10,550–11,256] | 10,313 [10,232–10,447] |
| Direct redraw suite                       |       1,565 |      1,807 |          562 [561–564] |          788 [778–794] |
| Two correct initial window paints         |         862 |        713 |          235 [224–249] |          245 [239–253] |

- Run `node rust/benchmark.mjs --scenario check,test,wasm --mode clean --rounds 1 --warmups 0` and repeat with `--mode edit --rounds 3 --warmups 1`. The latter alternates the equivalent MIDI condition in private copies. For the separate link samples use the same edit and `cargo test --locked -p blue-data --test project4 --no-run --message-format=json`, then time the reported executable separately. Both runs of this extra test coincided with other compiles. The first launch outlier was retained. After building the development WASM once, time `wasm-bindgen --target nodejs --out-dir target/node-dev target/wasm32-unknown-unknown/wasm-dev/blue_data_wasm.wasm` separately, six runs, first then five warm.
- In isolated desktop copies use `cargo build --locked` and `cargo test --locked --no-run`. Alternate the last digit of the `BACKGROUND` color between e and f in `style.rs` before each build/link pair. Direct redraw timing uses `timeline::tests::redraw --test-threads=1`. The after suite does additional edits. For startup build `--features zoom-probe`, use `--check-zoom-restarts 5` and time from immediately before child spawn to the second validated startup paint in [the probe](../../../apps/blue/src/zoom_probe.rs). In temporary copies the parent and child recorded system microseconds at those points. Report the first process and the next five. It covers initialization and scheduling to a usable painted workbench, excluding shutdown and physical presentation.
- Warm portable checks cost more. Compiler discovery is an additional fixed cost. The measurements include that cost and do not isolate it. Keep the direct pinned Cargo loop for a single edit. No timing thresholds were added to CI.

### Editor ownership and invalidation

[Draft coordination](../../../apps/blue/src/workbench/drafts.rs) keeps preparation, publication and history decisions together. Field validation, composition, focus and local cancellation stay in the editor. [Mixer delivery tests](../../../apps/blue/src/workbench/mixer/publication_test.rs) exercise replaced roots, same-frame replacement inputs, delayed Cut, new and existing effect dialogs, stale send acknowledgment and dock changes. Review found a missing rejection cleanup, stale callback paths and competing effect and timeline rename starts. Fixes guard the initiating field before settlement, limit cleanup to the matching request, and prevent conflicting starts in both directions. Invalid edits and competing fields stay recoverable. Earlier accepted edits survive a later save conflict. Project redo preserves pending inspector input and the branch. Playback invalidation still precedes synchronous publication.

The existing projection dependency check was already selective. [Redraw tests](../../../apps/blue/src/workbench/timeline/tests/redraw.rs) measured the following counts per transition in the order render / project notification / player notification / Score rebuild. Shared cases matched before and after. Pan and send cases extend the baseline.

| Transition                                                                                                           | Counts        |
| -------------------------------------------------------------------------------------------------------------------- | ------------- |
| Idle                                                                                                                 | 0 / 0 / 0 / 0 |
| Unrelated project event, fader, tail, pan, send, effect definition, bypass, meter preference or unlinked Master gate | 1 / 1 / 0 / 0 |
| Linked gate, linked group rename or Mixer enablement                                                                 | 1 / 1 / 0 / 1 |
| Playback progress                                                                                                    | 1 / 0 / 1 / 0 |
| Selection                                                                                                            | 2 / 1 / 0 / 0 |
| Drag press or preview                                                                                                | 1 / 0 / 0 / 0 |
| Drag release                                                                                                         | 1 / 1 / 1 / 1 |

Mixer edits include commit, undo and redo. [Meter coverage](../../../apps/blue/src/workbench/mixer_test/meters.rs) includes ordinary changed frames from silence to −6.0 and +1.9 dBFS with clipping and a separate real-engine stop/restart. Neither advances project history or reconstructs the Score. Timeline, arrangement and Mixer registrations use their owning bind helpers. Window, docking, floating, fullscreen, restoration and close tests passed.

**Keep the current desktop crate.** [History](../../../apps/blue/src/history.rs) uses blue-data. [File publication](../../../apps/blue/src/project/file.rs) needs the atomic-file helper. [Session](../../../apps/blue/src/project/session.rs) imports playback scope and snapshot types, which depend on engine meter layout. Tests and neighboring code also use parent imports and desktop fixture helpers. Extracting the pure parts would still leave the tested GPUI gestures and final binary link in the desktop crate. The timings establish a link cost, without demonstrating that a new crate eliminates it. Reconsider with a representative headless consumer or measured reduction in edit cost.

Keep read-only compilation snapshots separate from history. Host preparation clones the document and ordinary refresh still generates CSD synchronously. Consider sharing after profiling generation on larger projects. Preserve the document and revision guard, prior project after failed replacement, explicit host grants, stop and cancellation, and rejection of stale results. A model clone alone cannot restore allocation state or redo authority.

### Effect storage experiment

**Retain the boxed variant with a reusable detached candidate.** The [experiment](../../../rust/experiments/effect-sharing/README.md) preserves exact alternatives against `f4017b047`, commands, source and prepared hashes, control IDs, definition sizes and deterministic edits. The active Box version validates structural transitions against the immediately previous state. Control and definition steps reuse a candidate. Only a successful complete edit swaps it into the document. History and the public adapters are unchanged.

Compared baseline, Box and Arc in release mode with the same native example, CLI and inputs. First ran the native effect suites and full native, Node and Chromium live parity on each. The two final measurement passes used forward then reverse order, three warmups and twelve samples per version and input per pass. All per-operation Node XML and CSD digests matched. Kept startup, XML load, setup and output validation outside the timed edit. Independent review added a live reader immediately before bypass and separated the allocation pass from retained XML and extra documents. The final harness forwards zeroing and reallocation to the system allocator. Reran the reader tests on all variants and repeated the measurements.

The study batch fell from 20.65 to 16.94 μs. The real project's native batch intervals overlap, while its WASM batch fell from 87.52 to 68.94 μs. The nested case also benefits. Some real single-edit timings varied across runs, with no consistent single-edit win. Arc substantially improved replay and document clones, but added 16,000 bytes per 1,000 retained records and raised the nested bypass cost with a retained reader from 0.17 to 13.12 μs. Copying a document accounts for a small portion of GPUI draft creation. No convincing paint improvement justifies shared effects throughout the model. A change back to the prior preparation can be made independently of the file format.

#### Native storage and timings

Live heap bytes relative to the loaded document after 1,000 undoable edits. The last column reports the signed delta after the history vector is dropped. All three results matched for that column. A negative value means the final document uses slightly less heap than the initial one.

| Input    |   Baseline |        Box |        Arc | After release |
| -------- | ---------: | ---------: | ---------: | ------------: |
| study    |  2,293,000 |  2,293,000 |  2,309,000 |         -1814 |
| nested   | 60,033,000 | 60,033,000 | 60,049,000 |         -8534 |
| patterns |  4,686,000 |  4,686,000 |  4,702,000 |          -891 |

The next tables show microseconds per operation, median [25th–75th percentile]. Each history sample covers 1,000 steps, divided by 1,000. Reader means a retained access to the previous document throughout the write. The projection excludes the full document copy.

##### Insert study (native)

| Operation                  |            Baseline |                 Box |                 Arc |
| -------------------------- | ------------------: | ------------------: | ------------------: |
| document clone             |    2.98 [2.86–3.70] |    2.83 [2.79–3.48] |    1.71 [1.67–1.76] |
| effect projection          |    0.83 [0.83–0.83] |    0.79 [0.75–0.83] |    0.79 [0.75–0.83] |
| draft clone and projection |    3.75 [3.71–3.79] |    3.67 [3.62–3.71] |    2.56 [2.49–2.62] |
| generate csd               | 15.81 [15.57–17.57] | 15.54 [14.78–16.67] | 15.38 [14.90–15.93] |
| control                    |    1.42 [1.36–1.46] |    1.42 [1.32–1.55] |    1.29 [1.25–1.38] |
| control with reader        |    1.33 [1.32–1.38] |    1.33 [1.29–1.34] |    1.25 [1.25–1.29] |
| definition                 |    1.21 [1.17–1.21] |    1.17 [1.16–1.17] |    1.17 [1.12–1.17] |
| definition with reader     |    1.17 [1.17–1.21] |    1.17 [1.12–1.26] |    1.17 [1.12–1.17] |
| batch                      | 20.65 [20.40–20.92] | 16.94 [16.61–17.25] | 17.12 [16.36–17.25] |
| batch with reader          | 20.58 [20.49–20.97] | 17.29 [17.17–17.55] | 16.94 [16.62–17.12] |
| late rejection             |    5.79 [5.67–5.92] |    2.29 [2.25–2.33] |    2.19 [2.12–2.29] |
| late rejection with reader |    5.71 [5.67–5.81] |    2.25 [2.21–2.31] |    2.17 [2.12–2.25] |
| bypass                     |    0.17 [0.17–0.21] |    0.21 [0.17–0.21] |    0.17 [0.17–0.21] |
| bypass with reader         |    0.19 [0.17–0.21] |    0.17 [0.17–0.21] |    0.71 [0.71–0.75] |
| bypass noop                |    0.17 [0.17–0.17] |    0.17 [0.17–0.17] |    0.12 [0.12–0.17] |
| bypass noop with reader    |    0.17 [0.17–0.17] |    0.17 [0.12–0.17] |    0.17 [0.12–0.17] |
| undo                       |    0.92 [0.90–0.92] |    0.90 [0.88–0.92] |    0.12 [0.12–0.13] |
| redo                       |    0.91 [0.90–0.92] |    0.90 [0.88–0.91] |    0.12 [0.12–0.13] |

##### Patterns (native)

| Operation                  |            Baseline |                 Box |                 Arc |
| -------------------------- | ------------------: | ------------------: | ------------------: |
| document clone             | 22.90 [22.45–23.01] | 23.21 [22.80–23.33] | 14.12 [13.99–14.30] |
| effect projection          |    1.29 [1.25–1.29] |    1.29 [1.29–1.33] |    1.31 [1.29–1.62] |
| draft clone and projection | 24.19 [23.91–24.51] | 24.42 [23.91–24.89] | 15.21 [15.04–15.34] |
| generate csd               |       739 [722–749] |       747 [718–766] |       727 [716–736] |
| control                    |    3.90 [2.78–4.94] |    5.40 [2.57–7.31] |    3.79 [2.65–4.75] |
| control with reader        |    4.40 [3.80–5.29] |    6.08 [3.12–7.92] |    3.90 [3.45–4.62] |
| definition                 |    3.17 [2.00–3.54] |    4.21 [2.77–5.16] |    2.21 [2.02–2.34] |
| definition with reader     |    4.17 [3.53–4.58] |    4.38 [3.08–5.59] |    3.08 [2.79–3.66] |
| batch                      | 45.62 [43.40–47.05] | 41.98 [35.99–48.21] | 35.98 [35.54–37.53] |
| batch with reader          | 49.48 [46.27–51.89] | 44.10 [39.09–51.72] | 38.77 [38.41–39.90] |
| late rejection             | 13.79 [12.36–14.92] |   8.15 [5.88–11.55] |    6.35 [5.54–6.74] |
| late rejection with reader | 14.33 [12.78–15.90] |    7.71 [6.22–9.42] |    7.19 [6.42–8.19] |
| bypass                     |    0.92 [0.38–1.55] |    1.48 [0.38–2.16] |    0.38 [0.28–0.55] |
| bypass with reader         |    1.25 [1.03–1.64] |    1.21 [0.71–1.58] |    2.54 [2.31–2.89] |
| bypass noop                |    1.02 [0.89–1.41] |    1.38 [0.95–1.80] |    0.58 [0.50–0.75] |
| bypass noop with reader    |    1.00 [0.95–1.18] |    1.15 [0.91–1.43] |    0.90 [0.75–1.11] |
| undo                       |    1.61 [1.59–1.69] |    1.62 [1.57–1.63] |    0.13 [0.12–0.13] |
| redo                       |    1.58 [1.54–1.60] |    1.57 [1.54–1.61] |    0.13 [0.13–0.13] |

##### Nested study (native)

| Operation                  |            Baseline |                 Box |                 Arc |
| -------------------------- | ------------------: | ------------------: | ------------------: |
| document clone             | 14.56 [14.38–14.75] | 14.42 [14.33–14.60] |    1.67 [1.62–1.68] |
| effect projection          | 10.85 [10.71–11.01] | 10.50 [10.42–10.58] | 10.56 [10.45–10.79] |
| draft clone and projection | 25.31 [25.25–25.76] | 25.15 [24.99–25.83] | 12.54 [12.08–12.89] |
| generate csd               | 15.38 [15.29–15.54] | 15.60 [15.28–15.76] | 15.56 [15.17–15.93] |
| control                    | 13.96 [13.62–14.14] | 13.75 [13.54–13.93] | 13.54 [13.45–13.62] |
| control with reader        | 14.29 [14.02–14.43] | 13.79 [13.75–13.84] | 13.62 [13.49–13.88] |
| definition                 | 13.50 [13.38–13.54] | 13.12 [13.03–13.21] | 12.94 [12.88–13.07] |
| definition with reader     | 13.90 [13.61–14.39] | 13.38 [13.33–13.45] | 13.02 [12.88–14.81] |
| batch                      |       439 [427–442] |       342 [334–346] |       348 [334–355] |
| batch with reader          |       423 [418–428] |       345 [335–351] |       367 [337–685] |
| late rejection             | 94.79 [91.90–96.40] | 21.17 [20.83–21.60] | 23.77 [20.88–25.22] |
| late rejection with reader | 95.29 [92.85–99.35] | 21.38 [20.96–22.21] | 23.25 [20.82–27.72] |
| bypass                     |    0.17 [0.17–0.17] |    0.21 [0.17–0.21] |    0.21 [0.17–0.21] |
| bypass with reader         |    0.17 [0.17–0.22] |    0.25 [0.21–0.46] | 13.12 [12.32–14.79] |
| bypass noop                |    0.17 [0.17–0.25] |    0.19 [0.17–0.29] |    0.27 [0.12–1.19] |
| bypass noop with reader    |    0.23 [0.17–0.33] |    0.19 [0.17–0.26] |    0.58 [0.12–1.65] |
| undo                       | 19.56 [19.40–19.79] | 19.21 [18.68–19.76] |    0.25 [0.21–0.26] |
| redo                       | 18.53 [18.35–18.61] | 18.34 [17.93–18.67] |    0.14 [0.13–0.14] |

#### Node WASM timings

The same unit and distribution apply. Calls include the WASM wire transfer, Rust parsing and result construction. Each JS encoding row measures only JSON creation. This public adapter releases the inverse. It exposes neither private replay nor a native heap or retained document counter. Chromium participated in correctness checks.

##### Insert study (wasm)

| Operation                  |            Baseline |                 Box |                 Arc |
| -------------------------- | ------------------: | ------------------: | ------------------: |
| effect projection          | 10.96 [10.07–14.45] |  10.81 [9.98–14.35] |  10.81 [9.87–13.65] |
| generate csd               | 39.98 [37.31–44.78] | 39.98 [37.91–42.60] | 39.44 [37.16–57.55] |
| control                    |    8.44 [6.99–9.69] |    8.10 [6.93–9.14] |    7.96 [6.58–8.65] |
| control JS encoding        |    0.38 [0.33–0.46] |    0.38 [0.33–0.42] |    0.38 [0.33–0.42] |
| definition                 |    6.31 [6.21–6.82] |    6.38 [6.28–6.54] |    6.31 [6.21–6.46] |
| definition JS encoding     |    0.33 [0.33–0.38] |    0.33 [0.33–0.33] |    0.33 [0.33–0.38] |
| batch                      | 39.25 [38.23–40.16] | 33.50 [32.91–33.82] | 32.85 [32.49–33.52] |
| batch JS encoding          |    0.67 [0.66–0.67] |    0.69 [0.67–0.71] |    0.67 [0.62–0.68] |
| late rejection             | 27.56 [24.68–31.92] | 18.60 [17.70–20.08] | 18.15 [17.06–22.66] |
| late rejection JS encoding |    0.71 [0.70–0.79] |    0.73 [0.71–0.83] |    0.71 [0.67–0.84] |
| bypass                     |    2.29 [2.21–2.64] |    2.23 [2.12–2.33] |    2.46 [2.21–2.91] |
| bypass JS encoding         |    0.25 [0.25–0.25] |    0.25 [0.25–0.25] |    0.25 [0.24–0.25] |
| bypass noop                |    2.06 [2.00–2.17] |    2.10 [2.00–2.29] |    1.98 [1.95–2.09] |
| bypass noop JS encoding    |    0.25 [0.25–0.29] |    0.25 [0.25–0.29] |    0.29 [0.25–0.43] |

##### Patterns (wasm)

| Operation                  |            Baseline |                 Box |                 Arc |
| -------------------------- | ------------------: | ------------------: | ------------------: |
| effect projection          | 11.12 [10.99–11.33] | 11.04 [10.77–11.35] | 10.85 [10.78–11.05] |
| generate csd               |       925 [889–989] |     1025 [969–1085] |       907 [863–996] |
| control                    | 25.60 [21.56–28.93] | 27.85 [21.27–33.92] | 20.08 [17.05–24.18] |
| control JS encoding        |    0.29 [0.25–0.29] |    0.29 [0.29–0.29] |    0.29 [0.25–0.29] |
| definition                 | 20.35 [16.82–25.51] | 22.33 [16.99–26.72] | 17.87 [15.08–23.72] |
| definition JS encoding     |    0.33 [0.33–0.33] |    0.33 [0.33–0.34] |    0.37 [0.33–0.42] |
| batch                      | 87.52 [84.85–94.80] | 68.94 [62.77–76.01] | 67.06 [62.25–70.12] |
| batch JS encoding          |    0.67 [0.62–0.67] |    0.62 [0.62–0.67] |    0.62 [0.62–0.67] |
| late rejection             | 53.90 [50.22–56.53] | 41.54 [35.52–49.30] | 34.85 [28.49–37.83] |
| late rejection JS encoding |    1.04 [0.62–1.46] |    0.67 [0.62–0.67] |    0.62 [0.62–0.64] |
| bypass                     |    8.48 [6.40–9.68] |  12.29 [6.38–14.75] |    6.31 [5.11–6.77] |
| bypass JS encoding         |    0.21 [0.21–0.21] |    0.21 [0.17–0.21] |    0.17 [0.17–0.18] |
| bypass noop                |   8.58 [6.94–11.22] |   8.62 [7.49–12.96] |    5.96 [5.31–7.24] |
| bypass noop JS encoding    |    0.19 [0.17–0.21] |    0.19 [0.17–0.21] |    0.21 [0.17–0.21] |

##### Nested study (wasm)

| Operation                  |            Baseline |                 Box |                 Arc |
| -------------------------- | ------------------: | ------------------: | ------------------: |
| effect projection          |       106 [105–110] |       106 [106–106] |       109 [107–114] |
| generate csd               | 25.12 [24.86–25.93] | 25.08 [24.94–25.84] | 24.29 [24.04–24.84] |
| control                    | 34.17 [31.21–37.75] | 32.90 [31.21–36.29] | 30.46 [29.41–32.15] |
| control JS encoding        |    0.29 [0.25–0.29] |    0.29 [0.28–0.29] |    0.29 [0.29–0.29] |
| definition                 | 23.75 [22.62–26.66] | 26.83 [24.21–31.48] | 28.52 [25.08–33.85] |
| definition JS encoding     |    0.29 [0.29–0.33] |    0.29 [0.29–0.33] |    0.29 [0.29–0.30] |
| batch                      |       540 [531–556] |       468 [461–475] |       464 [459–471] |
| batch JS encoding          |    0.62 [0.62–0.67] |    0.62 [0.58–0.62] |    0.62 [0.58–0.67] |
| late rejection             |       108 [104–114] | 38.75 [35.88–47.45] | 33.40 [32.21–40.28] |
| late rejection JS encoding |    0.67 [0.62–0.76] |    0.62 [0.62–0.64] |    0.62 [0.62–0.62] |
| bypass                     |    2.02 [1.86–2.32] |    1.92 [1.77–2.22] |    2.31 [1.83–2.91] |
| bypass JS encoding         |    0.21 [0.21–0.21] |    0.21 [0.21–0.21] |    0.25 [0.21–0.29] |
| bypass noop                |    1.73 [1.71–1.84] |    1.69 [1.62–1.79] |    1.65 [1.62–1.84] |
| bypass noop JS encoding    |    0.21 [0.21–0.21] |    0.21 [0.21–0.21] |    0.21 [0.21–0.21] |

#### GPUI draft and paint

Two offscreen runs per version in opposite order with four warmups then 12 samples per input, using the unoptimized desktop test profile. Times are microseconds, median [25th–75th percentile]. Draft creation includes registering the dialog. Clone is a separate document clone. Acceptance measures the headless input dispatch until the first row canvas paint with the expected key, changed name and committed revision. This includes GPUI scheduling. Every accepted gesture produced two callbacks on the measured row. These are logical paint callbacks and do not measure display scanout.

| Input  | Version  |               Clone |   Draft creation | Accept to row paint |
| ------ | -------- | ------------------: | ---------------: | ------------------: |
| study  | Baseline | 18.94 [15.67–22.85] |    278 [187–322] | 14107 [12167–15833] |
| nested | Baseline | 37.04 [33.34–40.56] | 1210 [1132–1279] | 13645 [13188–14348] |
| study  | Box      | 20.71 [17.83–24.59] |    273 [258–308] | 13219 [12593–15217] |
| nested | Box      | 35.92 [34.55–38.31] | 1184 [1148–1215] | 13558 [12926–14446] |
| study  | Arc      | 16.58 [15.26–17.44] |    266 [244–275] | 12921 [12288–13550] |
| nested | Arc      | 16.27 [14.93–17.41] | 1149 [1137–1201] | 13637 [13128–14330] |

### Integrated checks and archive prerequisites

- Run [the source check](../../../scripts/rust-source-check.mjs) with the external pinned CLI and verified engine as shown in the [guide](../../../rust/README.md#standalone-builds). The final rehearsal exported 715 tracked files. It denied filesystem access to the source and common checkouts and used fresh independent targets, an isolated home and provisioned offline Cargo caches. No packages, skills, workspace JS dependencies, inherited build wrappers or previous artifacts were available to the builds. Locked native data and blue-host builds, workspace tests, release Node and web WASM generation, desktop checks and unsigned local macOS packaging passed. Removing the sine fixture failed by name. The supplied arm64 engine from `f649dde350a912629d8a7b1b0ad5119cc3231dda` had SHA-256 `47582ecd76250085232406a18ee2fc230dc2e50944ef502373a1dee66c0fdcf8`. The original artifact verification, vcpkg baseline, SDK checks and release choices remain. Verified both executables, plist values, icon and 21 staged notice files. A missing explicit engine and damaged GPL text failed by name and restored inputs passed.
- Verified the [helper distribution](../../../packages/blue-java/README.md) with clean Maven tests and verification independent of Electron. Only the helper tree and ten root license files were required. After review the 46 tests include full embedded Python inventory, byte equality and link checks. The new notice retains the versioned third-party table. The Java source remains EPL-2.0 with the existing mixed Python licenses. Staging without old assets succeeded and verified runtime health. Missing, unexpected and altered distribution or stage inputs and stale JAR modules were rejected. The installed CLI consumer passed all five smoke groups. The seven opt-in Rust tests with `BLUE_JAVA_JAR` passed including pmask, refusal, timeout and cancellation coverage across ordinary and explicit tests. No runtime path is granted by the test environment.
- `pnpm rust:verify` passed 445 ordinary Rust tests, 16 harness and 54 adapter tests. Each of native Rust, Node and Chromium WASM passed 69 timing, 414 XML, 281 CSD, 211 playback and Blue Live, 30 runtime, five meter, 126 resource and 32 host comparisons. All 60 PianoRoll test bodies were retained and discovered under [nine modules](../../../rust/crates/blue-data/tests/piano_roll/main.rs). The BSB exports preserve 22 public names. The six [shared inputs](../../../rust/fixtures/README.md) preserve their original bytes and licensing.
- Both `pnpm rust:ui:test` and `pnpm rust:ui:verify` passed 672 tests. Sixteen were opt-in. The thirteen offline tests and the separate measurement probe passed. Two physical audio tests were left off. The full cross-runtime offline audio suite included JavaScript, Python and Clojure with the explicit standalone helper. The ordinary unchanged-meter and injected changed-meter cases run without a device. See [desktop comparison](../desktop-workbench/evidence.md#phase-655-editor-coordination).
- `pnpm test`, `pnpm lint`, `pnpm test:governance`, `pnpm spec:check`, `git diff --check` and both locked license inventories passed. Lint reported 127 warnings and no errors. There were 34 portable and 871 desktop declarations. Metadata checks and local unsigned staging do not certify a release.
- Preserve all 134 source path identities and 77 distinct originals. All loaded and round-tripped. The [generation manifest](../../../rust/parity/generation-manifest.json) still pins 46 paths and 27 originals producing host-free realtime and disk CSD, with the other first diagnostics unchanged. Ten originals are unique to Electron, including six same-path variants and four additional paths. Before any archive, retain both licensed trees and reviewed digests, the live TypeScript sources and lockfile, matched visual baselines, release and SDK checks and the Electron path validation in [delivery tooling](../../../scripts/check-openspec-delivery.mjs). Keep the full differential and offline suites. Electron remains in maintenance mode.

## Rust editing and desktop review

On 2026-12-18 the review of `8a9571755` was checked against `9073705b5`. The [Rust](../../../rust/AGENTS.md) and [desktop](../../../apps/blue/AGENTS.md) instructions and [delivery guide](../../delivery.md) now identify where each decision belongs and how to test it. Ordinary module directories replaced 27 path overrides. The isolated layout change passed 175 desktop tests.

Independent review exposed positional [text edits](../project-editing/evidence.md#typed-command-rejection-and-history), misclassified foreign history records, a lost disk refresh on recent-list failure, blocking shutdown and late prompts targeting replacement windows. The fixes and focused regressions are part of the [integrated workbench checks](../desktop-workbench/evidence.md#workbench-lifecycle-and-recent-publication).

- `pnpm rust:verify` passed with live TypeScript comparisons across native Rust, Node WASM and Chromium WASM. Each passed 321 XML, 196 CSD, 195 playback and Blue Live pairs, 30 runtime pairs, 114 standalone resources and 14 host CSD comparisons. All 134 example paths (77 distinct originals) loaded before and after canonical reload. Portable generation stayed at 27 of 77 distinct projects (46 paths).
- `pnpm rust:ui:test` passed 190 tests with three opt-in tests skipped. Formatting, locked Clippy with warnings denied both with and without `zoom-probe`, the locked build, macOS bundle and packaged notice checks passed. The offline repeat and stop test passed separately with silent Csound.
- `pnpm test`, `pnpm lint`, `pnpm test:governance` and `pnpm spec:check` passed. Lint reported 127 warnings and no errors. `pnpm rust:licenses` matched 34 portable and 871 GPUI declarations. This is original GPL-3.0-or-later work in the existing component scopes. No new dependencies, bundled material or distribution changes.

## Phase 20.5 development workflow

On 2026-12-18 the [delivery workflow](../../delivery.md) and [roadmap](../../roadmap.md) were checked against the Rust checkout at `8a9571755` plus the Phase 20.5 changes. The [ownership map](../../../docs/modularization.md#rust-and-gpui-ownership) identifies the document, history, project session, publication and playback boundaries. Standing guidance names responsibilities and verification independently of the assistant used.

- **Workflow** — `pnpm spec:check` passed 8 current and active items and 24 archived changes. `pnpm spec:ready add-app-zoom` refused to close the pending keyboard, display and latency work. The checker reads delivery fields from prose and uses the pinned OpenSpec CLI for completion counts. The CLI counts task lines even inside fenced examples and comments. Reviewers still verify actual command results, matched captures and license decisions.
- **Reproduction** — A clean source export with the phase changes passed strict validation, all 11 governance tests, offline Cargo metadata checks and notice staging. In the disposable export, `pnpm spec:ready standardize-rust-development` accepted the completed change when restored to the active directory and rejected it after a `[~]` task was added. Replacing the portable workspace license with `NOASSERTION OR UNKNOWN` blocked both checking and printing the inventory.
- **Licensing** — Principle VI matches the Electron constitution at `d88265794e`. `CARGO_NET_OFFLINE=true pnpm rust:licenses` matched 34 portable and 871 GPUI package declarations. Both `--print` outputs matched their inventories byte for byte. The Lucide and Feather, Tree-sitter and Csound grammar notices matched the [locked sources](../../../apps/blue/README.md#provenance). The tools and guidance are original work under the repository default. Local metadata and notice verification do not settle the [remaining release review](../../../LICENSING.md#rust-dependency-and-bundle-review).
- **Packaging** — Both shell scripts passed `sh -n`. The rebuilt unsigned macOS app contained all 20 required files. `notices.sh check` compared them byte for byte with their sources. Tests rejected damaged and missing copies. `pnpm rust:ui:test` passed 175 tests with 3 ignored. Desktop formatting, both Clippy configurations and the locked build passed.
- **Independent review** — Fixed discrepancies with OpenSpec task counts, weak Electron source and capture checks, skipped checks under symlinked paths and unidentified terms in compound license declarations. Clarified fresh installation, tooling-only changes, Java opt-in and project opening modes. The initial self-review also added foldhash and BlueX7 provenance to the bundle.
- **JS editing example** — With the [two-phrase fixture](../../../rust/fixtures/targets.blue), applying a legacy `edit()` inverse after deleting the first phrase overwrote the next phrase. The [updated example](../../../rust/js/README.md#open-a-document) uses revision-bound `applyPatch()`. Verified title edit, undo, redo, save and disk CSD with the existing Node WASM build. A stale patch after deletion was rejected and the other phrase survived unchanged. All 17 wrapper tests passed. The legacy API is unchanged.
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

## Phase 104.5 Desktop host reliability

The two-worker probe used production Libraries workers on the macOS GPUI background executor with isolated shell stand-ins. Both blocked on searchItems after publishing their PIDs. An unrelated task finished in 0.026 ms before either search returned, and cancelling both workers reaped both PIDs. This single observation covers two workers, without a performance guarantee or a full physical multi-window test. Keep the existing scheduling. Headless tests cover rapid query changes, close/reopen and stale results.

The host tests cover process failure, a 2 MiB stderr flood, cancellation and a failed Share mutation without automatic retry. Only predefined diagnostic categories reach the user. Unknown text, credentials and XML stay out of the error. The existing helper passed all three opt-in SQLite profile tests. An inherited stderr descriptor on a non-Unix descendant could retain its reader. The helper itself starts no children.

The nine desktop dependency tests cover production imports, launch sites, helper dispatch, build-only Node requirements, allowed comparison tooling and staged artifacts. Independent review caught an unchecked Share selector and overly broad switch exemptions. The existing standalone source verifier now checks real staged Contents. Disposable staging used existing binaries with and without the helper, and detected a second script. CI checks sources and fixtures. This static check complements review of computed and transitive behavior. No full clean source build was repeated.

The ZeroMQ check rejects incorrect option lengths, keeps 4.3.5 pinned and names the shutdown signal. Poisoned layout locks stop future publication and wake the writer on close. A write already in progress may finish. Retained Electron colors gained semantic palette names across 19 view files. Compared their resolved values to the previous source, including the matched Blue Live and Virtual Keyboard baselines. Only formatting and constant references changed. Locked portable verification passed, as did 923 ordinary desktop tests, Clippy and desktop builds. No new production dependency, helper responsibility or packaged script.

## Phase 157 Desktop migration assessment

**Decision at f960f0d3f. Keep Electron as the release default.** Continue Rust development on the same shared XML and library contracts. There is no cutover, data conversion or archive step. For evaluation, work on copies, keep the originals and back up the shared library profile before changing it. Return to Electron by closing the Rust app and reopening the originals. Use the existing recovery process with both clients closed if a database needs restoration. Do not downgrade a schema or replace a live database.

Run `node scripts/check-electron-parity.mjs` or add `--json` for section and dimension counts. The [inventory](../../electron-parity.md) at this review had 69 single-status rows (67 Partial, Windows transport Open and developer tools unverified), 50 multi-dimensional rows (all include Partial, one also has Open, one also has an unverified cell) and a separate five-step cumulative checklist marked Partial. These categories overlap and differ in scope. A link check cannot establish the quality of a test. The eight checker tests, scoped formatting and lint passed. Review tightened missing pipe detection, checklist declarations and evidence links for Checked cells. Developer checks use existing tooling without changing desktop packaging.

The full `pnpm rust:verify` rerun passed after a stalled corpus child on the first run. Each native, Node WASM and Chromium WASM target passed 655 project XML, 438 CSD and 267 standalone resource cases. Host-backed comparisons passed 38 cases per target. TypeScript history copy, native and both WASM original and canonical loads passed 77 distinct originals across 134 paths. The [pinned generation manifest](../csd-generation/evidence.md#bundled-project-generation) still yields 27/77 originals and 46/134 paths in both host-free profiles. The other first diagnostics are 31 PythonObject, four Python Machines, two Python processors, four ClojureObject and nine External.

Repeated [the compatibility report](../../../rust/README.md#compatibility-report) with `--chromium`, the [Phase 129](../host-execution/evidence.md#phase-129-project-compatibility) reviewed JAR and only `--java-case automation1 --java-case python-processor --java-case clojure-sound-object`. The macOS arm64 CLI SHA-256 was `f9c7ac83bfa4ac77793f004511a3768ccb3f1e0537647299a1d13f2dfe768000`. All three verified digests generated realtime and disk CSD. The other 38 Java candidates and all external commands remained unexecuted. The report does not claim example audio verification.

[Desktop acceptance](../desktop-workbench/evidence.md#phase-156-project-menus-and-shortcuts) covers a controlled composition with real engine output. Manual end-to-end authoring, broader render and scheduled profiles, library workflows, visual differences and production Blue Share remain open. The [platform inventory](platforms.md) still requires Windows managed transport, Linux and Windows MIDI sessions and packaging, native fonts and file identity, real devices, zoom latency and multi-display work. No new hardware or non-macOS result. Reassess after measurable workflow improvements. Keep post-parity storage, tooling and helper retirement separate.

## Phase 165 Compatibility audit and CI

The [bundled project audit](bundled-project-compatibility.md) groups all 134 paths by their 77 original digests. The fresh host-free scan accepted all original and canonical projects in native Rust, Node WASM and Chromium WASM. TypeScript also passed stable save/reopen and history copy. The pinned generation manifest still covers 27 host-free successes for both realtime and disk and 50 first blockers. Three digest-matched cases have historical authorized Java generation. The other 38 Java candidates remain unrun and nine External first blockers remain deferred. The audit records desktop compile, playback and offline audio separately as unrun for the bundled corpus. The controlled desktop and audio fixtures are separate evidence.

The [workflow inventory](../../electron-parity.md) uses Verified for a linked observation, Partial for mixed outcomes, and specific Missing, Unverified, Deferred, Intentionally different and Not applicable dispositions. Its CI step reads the committed inventory and verifies repository-local links and anchors. Governance exercises absent or self-referential evidence links, invalid status, missing reasons and next checks, escaped examples, and malformed table rows. The 11 checker tests and 25 governance tests passed. An independent check used the CI's Node major version and verified every bundled path and digest against the current report and its source bytes.

The all-UI cumulative workflow and physical platform results remain partial. Windows managed transport is a release blocker and is tracked in the platform inventory. Electron remains the release default.

## Phase 179 Portable model measurements and retirement

Ran [the opt-in model harness](../../../rust/model-measure.mjs) on an Apple M3 Pro (arm64, Darwin 27.0.0) using the locked optimized Rust 1.91.0 example and live TypeScript reference under Node 26.13.1. The [raw report](model-measurement.json) records fixture digests, input revision `6023eadc5`, binary and harness digests, the reference build digest, and 20 samples after three warmups for each engine and fixture. Three reviewed host-free projects produced byte-identical canonical XML and realtime CSD. All file reads and process startup sit outside the timing intervals.

Median and observed range in milliseconds, from one sequential run on the same machine.

| Fixture                            | Operation    | Rust median (range) | TypeScript median (range) |
| ---------------------------------- | ------------ | ------------------: | ------------------------: |
| Structured pattern and BSB project | XML load     | 6.782 (6.677–7.049) |    17.323 (15.641–22.178) |
| Structured pattern and BSB project | XML save     | 1.504 (1.485–1.599) |      8.268 (6.412–10.575) |
| Structured pattern and BSB project | Realtime CSD | 1.353 (1.323–1.441) |       3.467 (3.042–6.335) |
| pvoc2                              | XML load     | 0.336 (0.329–0.364) |       0.943 (0.899–2.226) |
| pvoc2                              | XML save     | 0.078 (0.078–0.091) |       0.362 (0.347–1.591) |
| pvoc2                              | Realtime CSD | 0.076 (0.075–0.085) |       0.238 (0.200–0.341) |
| Electron pvoc2 title variant       | XML load     | 0.335 (0.332–0.361) |       0.952 (0.895–1.236) |
| Electron pvoc2 title variant       | XML save     | 0.078 (0.078–0.097) |       0.363 (0.346–1.944) |
| Electron pvoc2 title variant       | Realtime CSD | 0.076 (0.075–0.098) |       0.227 (0.197–0.446) |

Rust load includes `ProjectDocument` identity indexing. TypeScript load returns `BlueData` without a desktop document. The optimized native process runs separately per fixture. The Node process keeps its JIT and garbage collection across the workload. These are warm model operations. Matched cold and warm desktop startup, memory, timeline and dense editor latency, history growth, audio startup and stop/replay, live controls, render throughput and cancellation remain to be measured on the reference hardware.

The ordinary [console retirement test](../../../apps/blue/src/workbench/console/tests.rs) simulates 32 resets and detach/reopen lifetimes, checks every retired token, injects stale replies while a replacement owns the console and verifies that stale results cannot change the transcript or project. It passed in `pnpm rust:ui:verify`. The optional desktop zoom probe verified first paint in two windows on eight restarts after its seed launch. These results cover lifecycle correctness. Native worker exit, long-session resource retention and elapsed responsiveness need a separate matched run.

## Phase 180 Rust migration readiness

The [readiness assessment](migration-readiness.md) keeps Electron as the release default and records the Rust candidate gates, cross-app rollback and distinct helper and archival decisions. The [platform inventory](platforms.md#distribution-and-automated-verification) records the actual prior hosted outcomes and the remaining current platform results.

`pnpm rust:corpus --chromium` repeated XML original and canonical acceptance for 77/77 distinct originals and 134/134 paths. The live TypeScript reference passed stable save/reopen and history copy. `node rust/parity/generation.mjs` verified the host-free manifest, including 27 successes in both profiles, 46 successful paths and all 50 first diagnostics by distinct original. The three case-specific Java results remain historical. `pnpm rust:libraries:test` passed 32 Node helper and shared contract cases and 17 native Rust client cases, including read/write, exchange and recovery on disposable SQLite profiles. These checks used controlled inputs and avoided project script execution and live library profiles.

The full `pnpm rust:verify` passed on a disk-conservative rerun with Cargo incremental compilation and dev/test debug symbols disabled. Native Rust, Node WASM and Chromium WASM each passed 659 project XML cases, 442 CSD cases, 270 standalone resource cases and 38 controlled host comparisons. The Node adapter suite passed 97 cases. The first build was stopped when disk space ran low, and its newly generated Rust debug artifacts were removed before the rerun.

## Native Unified Library storage backend

Implemented Milestone A of decoupling GPUI from `packages/blue-app` (`native-unified-libraries`). Added the optional `unified-library` feature to `rust/crates/blue-host` (enabled by `apps/blue-gpui/Cargo.toml`) implementing SQLite schema v1/v2 creation and Machine metadata migration, `.startup.sqlite` and `.lease.sqlite` cross-process locking, `blue-libraries-state.json` persistence, fresh/backup recovery with preservation and rollback, FNV-1a payload hashing, verbatim raw XML slicing via `roxmltree`, `blue-data` resource classification, Unicode NFKC search normalization, full repository CRUD/search/paging, legacy Java XML import/export, and automatic `~/.blue` migration natively in Rust under `rust/crates/blue-host/src/libraries/native/`.

Switched `apps/blue-gpui/src/workbench/libraries/worker.rs` and `apps/blue-gpui/src/workbench/libraries/exchange/host.rs` `Source::User` paths to `Client::open_native` and `Client::recover_native` without `Runtime::discover()` or Node.js, and removed both sites from `reviewedSites` in `scripts/check-desktop-dependencies.mjs`. Added `unicode-normalization@0.1.24` (MIT/Apache-2.0) and `tinyvec@1.13.3` (Zlib/Apache-2.0/MIT) to `rust/licenses/{portable,gpui}.json` and `rust/licenses/unified-library.txt` (staged by `apps/blue-gpui/notices.sh`).

Verification:

- `node rust/toolchain.mjs portable fmt --check` and `portable clippy -p blue-host --all-targets --features unified-library -- -D warnings`: passed.
- `node rust/toolchain.mjs portable test -p blue-host --features unified-library --test libraries --offline`: 19 passed, 0 failed, 4 ignored (all 5 new non-ignored native unit/integration tests passed).
- Cross-app SQLite interop (`native_and_electron_helper_interoperate_on_shared_sqlite_profile --ignored` with built `blue-libraries.cjs`): 1 passed, 0 failed (0.48s), verifying exact `Snapshot`, `Node`, `ItemPayload`, hashes, and raw XML across Electron → native Rust → Electron for both supported and unsupported legacy items.
- `pnpm rust:licenses`: `portable` 131 declarations match; `gpui` 899 declarations match.
- `node scripts/check-desktop-dependencies.mjs`: passed.
- `pnpm rust:ui:verify`: passed (rustfmt, Clippy, desktop builds, 1,272 ordinary GPUI tests passed, 0 failed, 64 ignored — including `native_source_opens_and_reads_library_without_node_helper`).
- `pnpm rust:libraries:test`: passed (32/32 JS storage/share tests + 17/17 Rust helper tests).
- `pnpm test:governance`: passed (25/25 tests).
- `pnpm rust:verify`: passed (92 `blue-data` unit tests, 97/97 Node WASM tests, 38 host CSD comparisons across Native Rust, Node WASM, and Chromium WASM).

Remaining Milestone B scope: native Rust Blue Share HTTP client (`share/worker.rs`) and final removal of `rust/libraries/`, `library-bundle.sh`, `blue-libraries.cjs`, and `Runtime::discover()`.

## Native Blue Share and removal of Node library helper

Completed Milestone B (`native-blue-share`), porting Blue Share to native Rust in `blue-host`, flattening the temporary `native` module/API indirection (`Client::open`, `Client::recover`, `Repository`, `libraries/*.rs`), and removing `rust/libraries/`, `apps/blue-gpui/library-bundle.sh`, `rust:libraries:build`, and all desktop Node.js/`packages/blue-app` helper coupling.

Added `ureq = { version = "=3.5.0", default-features = false, features = ["rustls"], optional = true }` under `blue-host`'s `unified-library` feature. Implemented `rust/crates/blue-host/src/libraries/share_transport.rs` (strict manual host-only `CookieSession` rejecting `Domain=` and HTTP `Secure`, enforcing `__Secure-`/`__Host-` rules, 4096-byte cap, max 64 cookies, `Max-Age`/`Expires`, path-length-descending header order; `ureq::Agent` with `max_redirects(0)`, `max_redirects_will_error(false)`, `http_status_as_error(false)`, `max_idle_connections(0)`, 30s timeout, 16 MiB cap, loopback-only `http://127.0.0.1:<port>` override, `Retry-After` integer parsing, and allowlisted remote error codes with fixed recovery messages) and `rust/crates/blue-host/src/libraries/share.rs` (all 15 `ShareRequest` variants, category hierarchy validation, resource page/latest ordering validation, XML envelope validation, uncertain-write reconciliation fencing across modal close/reopen, `410 RESOURCE_REMOVED`, and `401` expiry).

Updated `rust/licenses/{portable,gpui}.json`, generated `rust/licenses/blue-share.txt` from exact cached license files (`ureq`, `ureq-proto`, `utf8-zero`, `base64`, `percent-encoding`, `rustls`, `ring`, `rustls-webpki`, `rustls-pki-types`, `webpki-roots`, `untrusted`, `zeroize`), and staged it in `apps/blue-gpui/notices.sh`. Tightened `scripts/check-desktop-dependencies.mjs` and its tests to enforce zero desktop Node helper exceptions and assert `rust/libraries/` and `apps/blue-gpui/library-bundle.sh` remain absent.

Verification:

- `node rust/toolchain.mjs portable test -p blue-host --lib --features unified-library --offline`: 92 passed, 0 failed, 17 ignored.
- `pnpm rust:libraries:test`: 9/9 passed (0.22s) — Unified Library CRUD/migration/import/export/recovery plus full Blue Share loopback HTTP round-trip, cookie isolation, redirect refusal, category cycles, `TERMS_NOT_ACCEPTED`, `410`, `401`, and reconciliation fencing.
- `portable fmt --all --check`, `portable clippy --workspace --all-targets --features blue-host/code-repository,blue-host/local-control,blue-host/unified-library -- -D warnings`, `portable check -p blue-host --lib --no-default-features --locked`: passed.
- `pnpm rust:licenses`: `portable` 148 declarations match; `gpui` 903 declarations match.
- `node scripts/check-desktop-dependencies.mjs` and `node --test scripts/check-desktop-dependencies.test.mjs`: passed (7/7).
- `pnpm rust:ui:verify`: passed (rustfmt, Clippy, default and `zoom-probe` builds, 1,275 passed, 0 failed, 61 ignored).
- `pnpm rust:verify`: passed (92 `blue-data` unit tests, full workspace tests including `blue-host/unified-library`, 97/97 Node WASM adapter tests, and 38 host CSD comparisons across Native Rust, Node WASM, and Chromium WASM; the first run hung in `corpus.mjs --chromium` and was cancelled cleanly before the passing rerun).

## Build and test speed improvements (2026-12-24)

Measured on Apple M3 Pro (12 cores, 18 GiB RAM, macOS) using the pinned toolchains (`1.100.1` for `apps/blue-gpui`, `1.91.0` for `rust/`). These changes supersede the earlier GPUI note that kept `incremental = false` when the app was much smaller (532 `.rs` files in `apps/blue-gpui/src/` at `820628417`).

1. **`f373c3f85` — GPUI incremental builds, `line-tables-only` debug info, CI `CARGO_INCREMENTAL=0` and concurrency:**
   - Enabled `incremental = true` under `[profile.dev]` in `apps/blue-gpui/Cargo.toml` and removed the redundant `[profile.dev.package.blue-data]` override.
   - Set `debug = "line-tables-only"` under `[profile.dev]` in `rust/Cargo.toml` (`wasm-dev` retains `debug = 0`).
   - Added `concurrency` cancellation and `env: CARGO_INCREMENTAL: '0'` to `.github/workflows/rust.yml`.
   - One-line edit timings in `apps/blue-gpui/src/main.rs` (`parse_input`): `check` 7.51s → 3.26s, `build` ~17.4s → 8.25s, `test --no-run` ~33.9s → 17.51s, `clippy --all-targets` ~19.3s → 11.82s (`target/debug/incremental` grew from 436M to 2.3G; first warmup rebuild was slower, confirming `CARGO_INCREMENTAL=0` in CI).
   - Back-to-back A/B on `blue-data` (`project4` edit build): `line-tables-only` 4.89–5.07s vs `debug = 2` 5.15–5.46s; `libblue_data-*.rlib` shrank from 153 MiB to 90 MiB (−41%).
2. **`96db26c03` — CI dependency caching and five-crate `opt-level = 2`:**
   - Added `actions/cache@v5` across `.github/workflows/rust.yml` jobs (Cargo registry plus Cargo 1.100 third-party `build/<crate>/` outputs excluding `blue-data`, `blue-gpui`, and `blue-host` for `gpui` and `gpui-cross-platform`; registry plus `rust/target/tools` for `parity`; registry for `physical-midi`).
   - Set `opt-level = 2` for `gpui`, `gpui-base`, `gpui-component`, `taffy`, and `tree-sitter` in `apps/blue-gpui/Cargo.toml`.
   - Full `apps/blue-gpui` test run (`1,651 passed; 109 ignored`): **54.49s → 19.29s** (2.8× faster); one-time rebuild took 1m 52s (`test` features) and 87.17s (`build` features); warm edit `test --no-run` 15.81s, `build` 6.62s; `target/debug` grew from 18G to 20G. One transient failure in `controls::tests::permission::a_render_never_replaces_a_file_or_leaves_its_folder` occurred on the first run and passed standalone (0.18s) and in the full rerun.
   - GitHub Actions cache restore/save behavior and runner timings remain to be verified after pushing.
3. **`d5f138880` — Single `blue-data` integration test binary (`tests/all.rs`):**
   - Set `autotests = false` in `rust/crates/blue-data/Cargo.toml`, added `tests/all.rs` covering all 125 suites (with `every_suite_is_listed` checking `.rs` files and module dirs containing `main.rs`/`mod.rs`), switched the lone `crate::xml` in `mixer_routing.rs` to `self::xml`, and updated `rust/README.md` and `rust/benchmark.mjs` to `--test all project4::` (so `rust/benchmark.mjs` `test` samples now compile the combined binary rather than standalone `project4`).
   - After `cargo clean --profile dev` in `rust/`: `rust/target/debug` dropped from **19G → 1.2G** (4.8G after full `pnpm rust:verify`), clean `blue-data` build + run took 38.16s, warm full rebuild dropped from **30.93s → 8.74–9.90s**, and warm single-suite `project4::` edit build + run took 6.72s (vs ~5.7s before). Full `pnpm rust:verify` passed (93 unit + 1,010 integration + 190 `blue-host` tests, 29 parity JS tests, 97 `rust/js` + corpus/generation tests, and 38 host CSD comparisons per target).
4. **Dropped redundant `zoom-probe` build in `ui-verify`:**
   - Removed the duplicate `cargo build --locked --features zoom-probe` from `rust/dev.mjs` (`clippy --all-targets --features zoom-probe` already compiles and checks that configuration) and updated `apps/blue-gpui/README.md` and `rust/AGENTS.md`.

## Phase 181 — Canonical Rust desktop design

At `ecbd0b403`, [Spec 082](../../../specs/082-normalize-app-typography/spec.md) defined the typography roles, but enforcement covered Electron. Constitution 7.1.0 and [DESIGN.md](../../../DESIGN.md#gpui-ports) now assign design decisions to Rust and retain Electron as the visual comparison. No release or application behavior changed.

The independent review found conflicting token ownership and retired type examples in the color guide. The guide now separates implementations and uses the seven-role catalog. Scoped formatting, link checks, the existing Electron typography audit and its 22 scanner tests, governance and OpenSpec checks passed. Runtime adoption and visual evidence belong to the subsequent desktop changes.

## Phase 193 — native test installers

The [installer guide](../../../apps/blue/packaging/README.md) records native tool selection, alternatives, provenance and installation. PR and development workflows use reusable Rust checks and native test packaging. The reference workspace tests remain on their existing base branches. Tagged publication is unchanged.

On macOS arm64, built the pinned dynamic client with CURVE and static sodium. Rehearsed with a debug Blue, real Release engine, Java distribution, examples, HTML manual and notices. Verified the ad hoc signed bundle, created a 114 MiB DMG, mounted it read-only, compared it to staging and detached it. A wrong protocol or revision and a substitute process exiting 1 failed the probes. Rechecked both AppImage asset digests and runtime license digest. The desktop dependency check accepted the rendered manual and rejected unexpected scripts in tests. Actionlint, shellcheck, 98 workflow checks, 16 workflow and dependency test groups, workspace lint and the desktop suite passed locally.

Independent review prompted explicit startup and identity probes, Windows shortcut and installation checks, upload retry handling, retention of the reference tests, checks on packaged scripts and negative workflow tests. Local rehearsal does not establish hosted Release builds, native Windows installation, Linux compatibility, UI startup, audio or production distribution approval. Check the run for the exact branch revision.

## Phase 210 Bundled project evidence

On macOS arm64 with Node 26.13.1, reran the inventory against the native, Node and Chromium artifacts built for 0f818fc16. The [refreshed inventory](bundled-project-compatibility.md) groups 134 paths by 77 original SHA-256 values. The [manifest](../../../rust/parity/generation-manifest.json) remained unchanged at SHA-256 `5b8c48bb18134e783e291bab11944fac33c257a9203cb9bd9a3500f00192ca12`.

- Ran `node rust/parity/corpus.mjs --chromium --compatibility-out /absolute/new-report.json` with a fresh destination and no host options. An earlier scan on a different build stalled at `transit.blue`. The final candidate completed without intervention. All paths passed the live TypeScript history copy, canonical reopen, native Rust and both WASM loads and reloads. The separate smoke fixture retained its expected first-load warning outside the corpus totals.
- Counted warnings by original. 76 originals warned in both TypeScript and Rust. On 11 originals across 14 paths TypeScript emitted `PP-LADSPA-RETIRED-DEFAULT` twice at `/blueData/projectProperties[1]/csladspaSettings[1]` and Rust once. Rechecked the duplicate paths directly in TypeScript. All other original warning counts matched. Rust warning counts matched between TypeScript saves and Rust canonical reloads. Trace the duplicate TypeScript diagnostic separately before claiming warning parity.
- Ran `node rust/parity/generation.mjs`. Independently compared every report path and input digest, both profiles on original and reload against the pinned hashes or first diagnostic. Node WASM generated 27 originals across 46 paths. The other 50 originals across 88 paths returned the same first diagnostic in both profiles. Live TypeScript generation comparisons were confined to the two digest-reviewed Sound examples.
- Ran `node --test rust/parity/compatibility.test.mjs rust/parity/corpus.test.mjs rust/parity/generation.test.mjs`. All 12 tests passed, including swapped results, changed source bytes, omitted aliases and cross-path evidence rejection. Rechecked the three historical Java path and digest pairs without executing them. The report had no Java host or additional controlled projects. All Java and desktop stages remained unrun in this scan.

No embedded scripts, External commands, playback or rendering ran. The [earlier Java evidence](#phase-157-desktop-migration-assessment) remains historical. No new Linux, Windows, physical device or audible result is implied. Original documentation only, with no change to examples, grants, license scope, dependencies, packaging or notices.

## Phase 215 Desktop measurement protocol

**Opt in on an isolated machine.** Use a disposable login or VM without access to personal home directories, credentials or network services. Direct both preference roots, temporary files, library locations and CSOUNDRC to empty private paths. Verify the actual resolved paths before startup. The [Electron entry point](../../../packages/blue-app/src/main/main.ts) sets userData from BLUE_VERIFY_USER_DATA_PATH but reads two legacy sources via the native home directory. GPUI's [zoom preference](../../../apps/blue/src/zoom/preferences.rs) also uses the OS home. During the earlier 214a baseline Electron reached the existing legacy Code Repository despite a temporary userData profile. Discard that profile for performance purposes. Do not use an isolated browser renderer, disabled library startup or a portable microbenchmark to stand in for a complete app launch.

### 215a Composition

1. Pin both release builds and engine, media, project and profile hashes, object counts, active panel, theme and zoom. Record machine, OS, display refresh, storage, capture tool, power state and thermal limitations. Use copies of the [exchange study](../desktop-workbench/evidence.md#phase-211a-authored-composition-exchange) and a separately hashed dense, script-free variant. Run the clients serially, alternating which goes first each pair. Log timeouts, incorrect results and warmups. Preserve pair index, order, input hash, action, monotonic endpoints, elapsed time and outcome. Report range, median and nearest-rank p95 for at least 20 successes. Keep failures in the denominator.
2. Use five fresh-process pairs on pristine profiles, with OS caching uncontrolled. Report these five as descriptive samples without a p95. Repeat using copies of a seeded profile with three discarded pairs and 20 recorded pairs. Time spawn to first displayed response to the same menu action, file acceptance to populated selectable Score and Save after one edit to both clean indicator and published file. Reopen outside the timer. Sample the entire process tree every 100 ms including helper and renderer processes. Report summed resident bytes at idle, open, peak, after history and five seconds after closing the project. This double counts shared pages and can miss short peaks. Report process exit separately.
3. Use three warmups and 20 pairs per interaction from reset copies. Preposition off the clock. Measure pan, selection, drag, Piano Roll note move and nested BSB knob input to first changed presented frame, then release to committed state separately. Check a block of 100 alternating one-step moves, 100 undo and 100 redo actions against semantic state and savepoint identity outside timing. Retain invalid runs. No timing threshold in ordinary tests.

### 215b Audio

Use [the Phase 211b variable study and fixed control](../desktop-workbench/evidence.md#phase-211b-exchanged-composition-audio) separately. Record the same engine, driver, buffers, clock uncertainty and storage class. Measure command to compile completion, first verified non-silent frame, Stop to worker retirement and replay onset independently. For these two 48 kHz stereo 16-bit files, find the first frame with an absolute sample above 50, allowing one 64-frame block plus the initial sine zero crossing around frames 12000 and 24000 respectively. A frame offset in a file gives no wall-clock device latency. Keep paced capture, accelerated null, offline and physical results separate.

For offline diagnostics, time monotonic pre-spawn through exit of a fresh Blue Engine process with the previously generated disk CSD. Use three warmup and 20 recorded pairs per study alternating Rust and TypeScript first, a new WAV each time, authored seconds divided by elapsed seconds and post-run comparison with the 211b PCM. Include process startup. Exclude project compilation, UI and PCM validation. Keep the larger study and desktop runs separate. For desktop cancellation use separate protected destination copies, trigger at the first callback at or above 5% and record actual progress. Time request to process retirement and staging cleanup. Require intact prior destination, no partial publication, then successful retry and verified PCM. Record any unsupported path as such.

### Measurements at 4289e32ab

The paired offline diagnostic used the four already generated Phase 211b CSDs in their project directory with the same Blue Engine executable (SHA-256 `dde7d4212b6a12c45fbd9f7a8eb239d2026d458b87e1eea2e1a5efbcdd521d57`), 48 kHz stereo, ksmps 64, WAV signed 16-bit, source WAV `a7d79e607a5c0619def7152e3fc17cf0147ea26a65d616acdc7057c4c31427e3`. Ran on Mac15,6 with macOS 27.0.1, Python 3.15.3 monotonic_ns backed by mach_absolute_time. OS cache, other processes and power state were uncontrolled. Invoked `blue-engine --run-csound -- -W -s -o <fresh-output.wav> <prepared.csd>` with an empty CSOUNDRC and disposable home. Validation ran after each timed interval. This isolates execution of those two compiler outputs on the same engine. It cannot rank application startup, compiler speed or driver latency.

| Study and CSD producer | Median ms |      Range ms | p95 ms | Authored seconds per second at median |
| ---------------------- | --------: | ------------: | -----: | ------------------------------------: |
| Variable Rust          |    29.800 | 29.093–36.873 | 32.179 |                                134.23 |
| Variable TypeScript    |    32.771 | 31.866–39.682 | 37.554 |                                122.06 |
| Fixed Rust             |    32.692 | 31.103–34.925 | 34.872 |                                152.94 |
| Fixed TypeScript       |    35.724 | 34.011–45.943 | 38.933 |                                139.96 |

Inputs were retained from the [211b study](../desktop-workbench/evidence.md#phase-211b-exchanged-composition-audio) recorded at de909d610. The timed action at 4289e32ab did not regenerate these CSDs. The Rust text embeds an absolute temporary media path. Preserve the raw digests when relocating inputs and record new digests for any rewritten paths.

| Input    | Rust disk CSD SHA-256                                              | TypeScript disk CSD SHA-256                                        |
| -------- | ------------------------------------------------------------------ | ------------------------------------------------------------------ |
| Variable | `6fdcc062c1278b08dd8f44e1021b02f491cb6bf3c23871070fc9727d31179cda` | `d8aee390c820cd68dfc0eb45c3b4210acf63fa9206cf7c536d9819022fd2579f` |
| Fixed    | `bc593f8b95a46d655ee4335a1d7c188c1f21bd5add0bd88d000b77af68d26de8` | `82e244d2e5f5f24f93aa6ec7a78832dae6608bf4124a42db5a5dbdea3ed9bac3` |

All 92 runs matched the respective baseline PCM byte for byte. First crossings were frames 12033 and 24001, with total lengths 192064 and 240064. The two PCM SHA-256 values are `4abaa8bee9c15fcbbeb656f63f05c5ba339f31fa41b326934cacb584187eac70` and `1b22d9a07e7732172677b71bdf5a6c8a7ff78d74299eafddeeecf95f41e289bb`. Each row below is in milliseconds, with warmups before the vertical bar. Variable ran first. TypeScript went first for the first warmup and Rust for the first retained pair. The order alternated within each study.

```text
variable rust 29.361, 29.65, 30.289 | 29.518, 29.105, 29.093, 30.796, 29.274, 29.218, 29.605, 29.984, 29.616, 30.524, 36.873, 31.839, 30.791, 31.255, 30.636, 29.446, 32.179, 29.325, 31.884, 29.177
variable ts 68.285, 34.156, 32.089 | 32.007, 32.693, 31.884, 32.406, 32.404, 32.125, 32.529, 31.866, 33.173, 31.934, 39.682, 37.554, 32.872, 34.508, 34.053, 32.848, 34.247, 32.03, 35.627, 33.23
fixed rust 30.663, 30.832, 30.525 | 33.549, 31.839, 32.041, 32.188, 32.91, 34.794, 33.508, 34.087, 33.624, 31.761, 31.103, 34.872, 34.925, 33.446, 32.474, 32.317, 33.333, 32.099, 31.901, 31.993
fixed ts 33.923, 33.475, 33.104 | 45.943, 37.383, 35.075, 35.171, 34.568, 35.159, 37.241, 38.567, 36.617, 34.011, 35.006, 35.538, 35.936, 35.66, 34.885, 35.787, 38.933, 36.221, 34.669, 36.35
```

The 215a app launch and dense-editor measurements, 215b large case, control-to-audio, stop/replay and cancellation timings remain open on an isolated test desktop. This session did not launch Electron for timing. Existing opt-in probes and deterministic tests stay separate. No new dependency, service, runtime helper, UI change or distribution input.

### Phase 215c Evidence reconciliation

At 4289e32ab on macOS, pnpm rust:libraries:test passed 14 ordinary tests and the separate [live SQLite comparison](../../../rust/parity/library-interop.mjs) with disposable profiles, including verified backup and restore, stale revisions, migration and newer-schema refusal. This exercised the repository clients. Full application rollback remains open in the [readiness assessment](migration-readiness.md#phase-215c-release-gates).

## Phase 216 OpenSpec audit

At `4289e32ab` the scan counted 335 archived changes and 24 active changes with 62 unchecked tasks. Each active change had unfinished work. Twelve still needed visual comparisons alone. The current specs contained 503 requirements. After whitespace normalization 487 matched archived deltas and 16 matched the initial baseline `6836632ac`. No duplicate active or current titles, repeated archived additions or missing archived additions surfaced. Five archives skipped spec changes. The older `2026-12-22-add-ordinary-pause-and-shared-audition` archive lacks metadata but its requirements and checks were present. Historical records were left intact.

The review corrected desktop helper policy after native storage and Blue Share, interactive versus positional project opening, Zak and Frozen generation eligibility, platform coverage and playback retirement. Independent review caught BlueX7 post code, shared control failure, transport edits and conflicting guidance. Compare the [live edit classification](../../../rust/crates/blue-data/src/project/operation/live.rs), [session fallback](../../../apps/blue/src/project/session.rs) and [playback tests](../../../apps/blue/src/project/keeps_playing_tests.rs). A healthy performance continues. Retirement for lost state preserves committed edits.

Eight broken relative paths and one incorrect heading were repaired. The non-archive Markdown scan checks relative files and heading fragments. Historical source links were checked against Git objects. These checks cannot establish runtime parity. The [migration audit](../project-xml/migration-audit.md), genuinely blocked helper I/O, Windows authentication on native builds, physical MIDI, multi-display checks, zoom latency and [desktop measurements](migration-readiness.md#phase-215c-release-gates) remain open. No installer or release decision changed.

Verification covers governance tests, the parity inventory checker, strict OpenSpec validation before and after archive, delivery readiness, lint and whitespace. Original documentation only. No runtime dependencies, helper responsibilities, assets, licensing or notices changed.

## Phase 217 Engineering audit

Source baseline `4289e32ab`. Findings are ordered by potential consequence. No public project corruption or gate mismatch was reproduced. The first two items are hardening opportunities for the portable model.

1. **Keep linked edits atomic.** [Channel changes](../../../rust/crates/blue-data/src/project/mixer/linked.rs#L47) mutate while collecting inverses. An internal plan with a valid Link followed by an out-of-range Remove can return an error after changing a channel. [Arrangement](../../../rust/crates/blue-data/src/project/instrument/editing.rs#L458) and [Score structure](../../../rust/crates/blue-data/src/project/score/structure/layout.rs#L344) can already have changed too. Private inverses and plan construction constrain reachable inputs. Preflight the entire ordered plan against source counts, group boundaries and identities before the first owner write, or stage and publish a validated candidate. Inject a bad second step across edit and replay. Assert unchanged XML, keys, history, revision, dirty state and redo. The [linked rename](../../../rust/crates/blue-data/src/project/mixer/editing.rs#L987) checks both slots before writing today. If changing it, obtain both mutable names before swapping either. Preserve independent old names on undo.
2. **Check routing agreement at the consumer.** [Gate production](../../../rust/crates/blue-data/src/project/mixer/gates.rs#L65) and [live routing](../../../rust/crates/blue-data/src/project/csd/live_mixer/routing.rs#L781) agree today on enabled Sends in Pre then Post order followed by each strip output, including Master output. Two unchecked reads and no final exhaustion test would miss drift or panic. Return a compile diagnostic for shortage or surplus before publishing the graph. Exercise both faults, disabled Post, enabled Pre and Post, distinguishable solo states and ordinary playback fallback. Also add a focused asset test for the [BlueX7 specialization](../../../rust/crates/blue-data/src/project/blue_x7/target.rs#L167). Check the voice signature, ordered adaptation and release markers, dispatch, PEG lookups and output in the exact retained body. The reviewed module digest protects different behavior.
3. **Keep worker ownership explicit.** Phases 214c–e addressed untrusted playback and permission state. The [reply path](../../../apps/blue/src/workbench/control_actions.rs#L36) takes a poisoned request only to cancel it. It cannot authorize or confirm an edit. The [launcher](../../../apps/blue/src/engine/server/launcher.rs) has 4,806 lines including a test module beginning at 2,795. Start with CSD layout parsing and report classification when changing those behaviors. Keep admission, pending recall, startup, handover and pass retirement together until tests prove teardown and cancellation across a proposed boundary. Preserve worker panic, stale delivery, stop and replay checks. Review [blocking joins](../../../rust/crates/blue-host/src/engine.rs#L1869) separately from routine disposal.
4. **Classify cleanup by effect.** The sixteen ignored values sampled in [engine.rs](../../../rust/crates/blue-host/src/engine.rs) split evenly between unsupported-platform arguments and joins. Keep explicit join failures visible to callers and preserve best-effort Drop. [Structure menus](../../../apps/blue/src/workbench/timeline/structure.rs) discard weak popup or timeline updates and a consumed press. They do not discard document mutation results at those sites. [External commands](../../../rust/crates/blue-host/src/external.rs#L703) keep the leader unreaped through pipe collection. Preserve the initiating error when reporting secondary cleanup failure.
5. **Prefer ordinary module paths.** When next touching [conflict handling](../../../apps/blue/src/workbench/library_item/publish.rs), [diagram data](../../../apps/blue/src/workbench/orchestra/blue_x7/algorithm.rs) and [refresh tests](../../../apps/blue/src/engine/server/launcher/refresh.rs), nest private children conventionally or explain the sibling layout. Check generated references first. [Shared audio fixtures](../../../rust/crates/blue-host/src/lib.rs) serve unit and integration targets. Preserve one source. The [aggregate Piano Roll suite](../../../rust/crates/blue-data/tests/all.rs) can use an ordinary module directory without introducing a separate test binary.

### Verification boundaries

On Apple silicon, Clippy passed with `-D clippy::undocumented_unsafe_blocks -D clippy::dbg_macro` on all targets of both default workspaces and with the host explicitly included via `--workspace` in portable checks. Portable defaults omit blue-host. The checks also passed with host `--no-default-features --features physical-midi` and desktop `--features physical-midi,gpui-kit/test-support`. The trial found four comments missing or separated from their unsafe calls. The change puts lifetime and ownership explanations at the calls. No executable logic, dependencies, release settings, lint policy or licensing changed. An all-target host build with JavaScript disabled exposed an unconditional console example. Its manifest now requires the existing JavaScript feature, like the MCP fixture requires local control. The default console example check passed. The simulated CoreMIDI callback test passed and exercises retired references without opening a device.

[Desktop CI](../../../.github/workflows/desktop-checks.yml) already runs separate Windows host and simulated desktop cases, plus Linux and macOS desktop tests. Trial the extra lints on Linux and Windows before adopting any permanent check. Native Windows credential and event checks and real MIDI devices remain in the [platform inventory](platforms.md).

## Phase 231 Windows verification

[Desktop checks](../../../.github/workflows/desktop-checks.yml) keep the seven named smoke checks. Windows now also runs both locked Clippy configurations and the full Blue headless suite with ignored names, reasons, platform exclusions and the tested revision in the job summary. Each check still runs after a failed sibling check if the build succeeded and the run was not cancelled.

[Audio correctness](../../../.github/workflows/audio-clip-correctness.yml) stages the pinned Windows x64 CURVE-enabled libzmq 4.3.5 DLL alongside the existing Csound 7 and release engine inputs. Two named, serial Rust loopback tests must actually execute with that DLL and engine. Missing, skipped or failed tests fail the job. The runner checks teardown. The workflow triggers and release decisions stay unchanged.

Reviewed ordering and failure propagation, including mutations of names, skip handling, command ordering, runner and cleanup. The release workflow validator passed 110 checks, its Node suite passed 15 cases and governance passed 26. No new runtime dependency, license or Node service. These are checks of workflow structure and test selection on macOS. A Windows run, negative client and physical qualification remain [open](../../changes/add-windows-engine-transport/tasks.md).

## Phase 236 Desktop ownership

[Markers](../../../apps/blue/src/workbench/markers_panel.rs) installs its view, tab and subscriptions together. The Workbench keeps the handles. The test floats and reveals the same entity, verifies focus, deletes one marker through the detached control, undoes the change, docks it and verifies release. The [timeline section](../../../apps/blue/src/workbench/timeline/section.rs) decodes known group and source tags at the projection boundary. Unknown groups remain inert. Nested PolyObjects inside Pattern templates retain the parent placement restriction. No XML, public model, WASM or rendering contract changes.

### Incremental test build sample

On macOS arm64 with Rust 1.101.0 and the desktop lockfile at `458e5bbff`, a disposable checkout used `node rust/toolchain.mjs gpui test --locked --bin Blue --no-run`. The warm unchanged run took 1.005 s. Each subsequent run added a trailing space to one diagnostic in the indicated file, accumulating the edits until the samples finished. The harness measured wall time and sampled the build process group roughly every 40 ms. Compiler spans include linking. Sampling misses short events. There was one trial per file. These are local diagnostics, outside correctness gates.

| Desktop source | Wall seconds | rustc span | ld span |
| -------------- | -----------: | ---------: | ------: |
| engine.rs      |       17.274 |     16.720 |   1.158 |
| settings.rs    |       12.655 |     11.696 |   0.767 |
| panels.rs      |       14.621 |     13.756 |   0.702 |

The macOS linker warned that the test binary’s unwind data exceeds the compact table limit. The three edits still linked and the tests passed. The locked normal dependency tree contained 18 distinct names starting with gpui, including platform and macro crates. Of 150 files under desktop src in a tests directory or with stems ending in test or tests, 148 referenced super. This naming heuristic excludes inline tests. All three edits rebuild the test binary and the measured link share alone offers little benefit from moving these coupled tests into a new crate. Keep the workspaces separate. Revisit only with an isolated, independently buildable module and comparable measurements.

The [maintainer index](../../../docs/README.md) links directly to setup, desktop checks and an example [requirement](../desktop-workbench/spec.md#requirement-local-track-publication-and-project-command-ownership) and [verification](../desktop-workbench/evidence.md#phase-233-independent-drafts-and-retirement). The [recheck](review-followups.md#delivery-and-remaining-checks) keeps the initial findings and links the results. Independent review requested an action after refocusing the floating Markers tab. The added test passed. Full isolated desktop verification passed 2,056 tests with 124 opt-in tests ignored, both Clippy passes and build. Original Rust and documentation with no dependency, licensing, Node, packaging or native service changes. No keyboard hardware or cross-platform timing claims.

## Phase 230m Installed workflows

[The installer check](../../../apps/blue/packaging/verify-installed.py) launches the delivered executable four times with separate disposable profiles. The [workflow inside Blue](../../../apps/blue/src/project/package_verification.rs) runs before profile loading, saved services, window creation or MIDI discovery. It verifies local assets, loads the controlled sine project, saves a separate file, reopens it and checks the same operations after rejecting an incompatible report with the production decoder. This exercises compatibility rejection without starting an engine. Compare Electron's packaged checks in [main.ts](../../../packages/blue-app/src/main/main.ts) at 13d3f609f.

Review tightened the catalog check to all 107 expected examples, local roots, macOS icon and version keys, the [AppImage job](../../../.github/workflows/appimage-compat.yml) artifact revision, bounded extraction, process group timeouts and clean per-run profiles. The macOS arm64 rehearsal used an actual debug executable with staged resources, then an ad hoc signed DMG mounted read-only and detached. All four checks passed. Negative controls rejected incorrect version, a missing example and an absent or linked manual. Mock checks covered damaged macOS metadata and Linux image and extracted paths for pushes and PRs, including stale suffix refusal. Scoped shell, dependency and notice checks passed, plus 110 workflow checks and 26 governance tests.

Locked desktop verification in isolation passed 2,123 tests, 125 ignored, both Clippy modes and build. Full portable verification passed on native Rust, Node WASM and Chromium WASM, including 960 XML cases, 588 CSD cases, 624 standalone resources, 38 host comparisons and all 134 example paths across 77 originals before and after canonical save. Release DMG, NSIS, Debian and AppImage jobs remain to be executed at this revision. The local rehearsal does not establish release signing, native Windows installation, physical audio or device initialization.

## Phase 273.5 Mixer and launcher test organization

Extracted the large inline modules to [Mixer tests](../../../apps/blue/src/engine/live/mixer/tests.rs) and [launcher tests](../../../apps/blue/src/engine/server/launcher/tests.rs). Their parents declare the same private test modules. Mixer keeps the existing dynamic, gain automation, Subchannel removal, cold insert and warm transfer children. The root guidance recommends separate modules for substantial suites and focused inline tests where they aid reading. No change to production visibility, queue ownership or runtime. No build speed claim.

On macOS the compiled desktop test binary at 3f9ae2263 and after extraction produced identical sorted output for `--list --format terse` and separately `--ignored --list --format terse`. All 2,767 names match, including 168 ignored cases. Of these, 100 are under `engine::live::mixer::tests::` (one ignored) and 49 under `engine::server::launcher::tests::` (eight ignored). The 28 relative fixture paths resolve to the original files. Filter names are unchanged. Ran the 140 ordinary and nine explicitly selected silent engine cases from both suites. No speakers or physical MIDI.

The [Clips launcher fixture](../../../rust/crates/blue-host/tests/clips_launcher.rs) uses exclusive directory creation, retrying a collision with a fresh process-local sequence. The new ordinary test allocates two captures concurrently beside a pre-existing directory and verifies cleanup leaves its marker intact. Also ran the host routing captures, locked portable and desktop verification, workspace tests, lint, strict OpenSpec checks and whitespace checks.

## Phase 298 Platform lint trial

The trial follows [Phase 217](#phase-217-engineering-audit). From the repository root use `node rust/toolchain.mjs <workspace> clippy --locked <options> -- -D clippy::undocumented_unsafe_blocks -D clippy::dbg_macro`. No allow attributes or workspace lint policy were added. No physical device is opened by these checks.

| Workspace | Options                                                                                                            |
| --------- | ------------------------------------------------------------------------------------------------------------------ |
| portable  | `--workspace --all-targets --features blue-host/code-repository,blue-host/local-control,blue-host/unified-library` |
| portable  | `-p blue-data-wasm --target wasm32-unknown-unknown`                                                                |
| portable  | `-p blue-host --all-targets --no-default-features --features physical-midi`                                        |
| gpui      | `--all-targets`                                                                                                    |
| gpui      | `--all-targets --features zoom-probe`                                                                              |
| gpui      | `--all-targets --features physical-midi`                                                                           |

All six configurations passed on Apple silicon at `5d200a0f8`, with the working source identical to the commit. The macOS-only `gpui clippy --locked --all-targets --features visual-audit` configuration also passed with both additional lints. Each run checked the exit status. The ordinary macOS debug test build separately reported an unused `rfd` dependency and a large compact unwind table. Neither warning came from the two trial lints.

All six table entries also passed on the Ubuntu x86_64 host using its clean checkout of `e32039b50`. That Linux trial covers the pushed source only.

[GitHub Actions on e32039b50](https://github.com/kunstmusik/blue/actions/runs/52154085712) used ordinary CI, without these two additional lint flags. The three host MIDI jobs, Linux headless checks, portable parity and the macOS and Windows installers passed. The macOS GPUI job was cancelled. The configuration still includes the macOS desktop suite and simulated MIDI coverage. Windows runs full headless tests in addition to its focused checks. It had 46 headless failures, including differences in short and long Windows temp paths, and Clippy failures in `recents/storage.rs`, `recovery/cleanup.rs` and `project/playback.rs`. The Linux installer failed its isolated profile check after the AppImage probe. Linux compatibility did not run.

Keep those CI failures separate from the lint trial. A local Linux trial and ordinary `-D warnings` builds cannot qualify the extra lints on CI. Run both additional flags on Linux and Windows CI, including the platform-specific code, and resolve diagnostics before adopting a permanent policy. Hardware MIDI and native audio qualification remain separate. No product, workflow, licensing or runtime changes.

## Phase 299 Module paths and test fixtures

The library publication conflict helper, BlueX7 algorithm diagram data and launcher refresh tests follow their module owners. The corresponding module names, visibility, existing source attribution and generated content are preserved. `blue-host` uses an explicit path for its shared audio fixture so library unit tests and separately compiled integration tests reference one source. No new production API or dependency.

The diagram is now in `apps/blue/src/workbench/orchestra/blue_x7/algorithm/data.rs`. The earlier BlueX7 delivery records refer to its path at the time. The diagram and conflict helper moved byte for byte. The refresh suite adjusts one relative fixture path to reach the same file.

All 2,856 desktop tests, including the same 190 ignored cases, matched by name before and after the moves. The focused host checks passed 7 unit and 11 enabled launcher integration tests. On macOS, `pnpm rust:ui:verify` passed 2,666 enabled tests, the build and Clippy. Lint, OpenSpec and whitespace checks passed. No hardware or cross-platform execution for this change.

## Phase 300 Live tests and media folder locking

The Mixer and launcher suites moved in [Phase 273.5](#phase-2735-mixer-and-launcher-test-organization). The remaining substantial `engine::live::tests` module now lives in `engine/live/tests.rs`. Its test names, visibility and existing fixture inputs remain intact. This is a readability change. No compile-time improvement is assumed.

The media import guard serializes staging and cleanup in shared directories. Its mutex contains only unit and retains no decision about the filesystem. Validation still happens on every attempt. A panic while setting up a temporary file could drop the cleanup owner while the same lock was held. Delaying that transfer until after unlocking prevents recursive acquisition. A private test lock isolates poisoning from other tests. Only this stateless synchronization rule is clarified here. Mutable editing, playback and authority state still fail closed.

The same 190 ignored tests and every prior enabled test were discovered, plus the new import regression. The 46 focused import and live tests passed. The replacement in this case has different contents and size, so this demonstrates revalidation without isolating file identity alone. On macOS, `pnpm rust:ui:verify` passed 2,667 enabled tests, the build and Clippy. Lint, OpenSpec and whitespace checks passed. No hardware or cross-platform execution for this change.

## Phase 324 Verification baseline

The [verification scope](../../delivery.md#verification-scope) now separates the local feedback loop, component checks, integration and packaged release verification. The [Phase 217 audit](#phase-217-engineering-audit) predates the shared Mixer suites. No code, build profile, CI selection or shipping dependency changed for this baseline.

### Local development

Revision `0bb2097b6`. Apple silicon Mac15,6 (12 CPUs, 18 GiB), Rust 1.101.0, Node 24.21.0, six build jobs and three Rust test threads. Time the entire command with `/usr/bin/time -p` from an isolated `git archive` export. Use `node rust/toolchain.mjs gpui` before each Cargo command below, the locked dev profile, existing registry and git downloads, and no cache flush. Rounds are individual observations in seconds, not thresholds.

| Operation                                                         |  First | Second |
| ----------------------------------------------------------------- | -----: | -----: |
| `build --locked --bin Blue`, fresh targets in independent exports | 131.96 | 104.84 |
| Same command, immediately after the first build                   |   0.98 |   0.36 |
| Focused test on already linked suite                              |   2.99 |   0.39 |
| Same test after one line changed                                  |  20.28 |  19.78 |
| Linked build following each test edit                             |   7.52 |   7.29 |

In the first export, run `test --locked --bin Blue --no-run` after both warm builds (128.62 s, includes test dependencies). Then run `test --locked --bin Blue -- --exact zoom::preferences::tests::valid_levels_and_steps` twice unchanged. Change `Self(100)` to `Self(100_u16)` in `src/zoom/preferences.rs`, run the test and build, then revert that line and repeat. Each filtered invocation ran one test. The first focused invocation includes first launch costs. Measure `du -sk apps/blue/target` after each clean build (3,107,804 and 3,108,252 KiB) and after the tests and edits in the first export (4,968,056 KiB). The macOS linker warned about compact unwind size. No inference about app startup or playback follows.

### Full integration

The Linux validation runs use Ubuntu 24.04.4 x86_64 on an Intel N100, four logical CPUs and 15 GiB RAM. Source the host toolchain environment, use Node 24.24.0, portable Rust 1.91.0 and desktop Rust 1.101.0. With two Cargo jobs and two Rust test threads, time two consecutive `pnpm rust:verify` runs followed by two `pnpm rust:ui:verify` runs. Existing targets followed the Linux acceptance run on `a0a5181ad`. The only changes to reach `0bb2097b6` were two TypeScript test cleanups. The portable graph had only a subset of features warm. The full portable runs exited successfully in 554 and 186 seconds (end minus start in whole seconds), including all 77 distinct examples over 134 paths on native Rust, Node and Chromium. The 38 host generation comparisons passed on each target. Both full desktop runs took 256 s, with 2,876 ordinary tests passing, 272 ignored, both Clippy passes and a linked binary each time. Test execution alone took 239.98 and 240.71 s. Before and after the four runs, `du -sk` reported 10,046,736 then 14,989,788 KiB for the portable target and 14,339,080 KiB both times for desktop. These totals include prior local artifacts. No physical device was exercised.

### GitHub Actions before changes

The last two pushes differ only in two TypeScript test files. From `gh api repos/kunstmusik/blue/actions/runs/<run>/jobs`, select the same seven completed jobs with success or failure in each run. Count seconds from each job's start through completion, sum before rounding, and measure elapsed from the first selected start through the last selected end. This excludes queueing, skipped dependencies, billing multipliers and all macOS jobs. The [second macOS installer](https://github.com/kunstmusik/blue/actions/runs/52323304755/job/161823266542) succeeded in 1,004 s, but its counterpart and the macOS checks were cancelled. These are comparable subsets, not total workflow costs.

| Run                                                                      | Ubuntu desktop / parity / MIDI (s) | Windows desktop / MIDI (s) | Linux / Windows installers (s) | Sum (runner min) | Elapsed (min) |
| ------------------------------------------------------------------------ | ---------------------------------- | -------------------------- | ------------------------------ | ---------------- | ------------- |
| [a0a5181ad](https://github.com/kunstmusik/blue/actions/runs/52321525108) | 799 / 380 / 96                     | 866 / 87                   | 1139 / 991                     | 72.63            | 19.07         |
| [0bb2097b6](https://github.com/kunstmusik/blue/actions/runs/52323304755) | 410 / 502 / 99                     | 1076 / 85                  | 986 / 990                      | 69.13            | 17.93         |

Ubuntu 24.04 desktop, parity and MIDI and the Windows installer passed. Both Ubuntu 22.04 installers missed the Rust release cache and failed the AppImage empty-profile probe **after** building Blue (732 / 601 s), the engine (138 / 131 s) and the client. Both Windows 2022 check lanes failed. [Windows host](https://github.com/kunstmusik/blue/actions/runs/52321525108/job/161817241139) rejected four Mixer sample paths and [Windows desktop](https://github.com/kunstmusik/blue/actions/runs/52321525108/job/161817240900) reported 46 headless failures on the first push. Cache state for the remaining jobs was not controlled. Keep those results visible when comparing later jobs. A timing difference between these runs does not demonstrate an improvement.

## Phase 325 Desktop verification scope

In the [baseline exports](#phase-324-verification-baseline), run `node rust/toolchain.mjs gpui clippy --locked --all-targets -- -D warnings` first. Keep that pass and the normal linked build. Only the second pass changes. The binary includes the entire optional zoom runner. No probe-specific test branch was found. The default pass checks the test harness and shared zoom helpers. Revisit both passes if a test-only probe branch appears.

In the first Mac export the all-target zoom pass took 27.82 s initially and 10.03 / 10.00 s after touching `apps/blue-gpui/src/zoom_probe.rs`. Binary-only with `zoom-probe` took 22.50 then 2.81 / 3.18 s but initially checked another 15 dependencies. The reviewer requested a non-incremental comparison.

In the second export set `CARGO_INCREMENTAL=0` like CI. After the unchanged 47.28 s default pass, all-target zoom took 22.38 s. Binary-only zoom took 19.93 s and selected a different graph. Explicit test support reused the prior binary check (0.46 s, excluded from comparisons). Touch the probe file before **every** measurement, changing the second pass only, in binary / all / all / binary order. Elapsed seconds:

| Second Clippy scope                                      | First | Repeat |
| -------------------------------------------------------- | ----: | -----: |
| `--all-targets --features zoom-probe`                    | 22.88 |  22.69 |
| `--bin Blue --features zoom-probe,gpui-kit/test-support` |  8.53 |   8.36 |

Adopt the second form. It avoids repeating test lint with the probe feature enabled and keeps the GPUI dependency features of the original lint graph on this host. No application feature or runtime command changes. Keep the separate unified-library suite because its feature combination differs from full portable verification, and the live SQLite peer requires its own executable lookup. Keep Chromium, the macOS MIDI checks, Windows named and full tests and every installer. Hosted time savings are unmeasured.

The integrated macOS `pnpm rust:ui:verify` passed 2,892 tests with 272 ignored, both lint passes and the normal build. Workflow validation, 16 workflow tests and 26 governance tests passed. Independent review checked the actual probe graph, Windows and macOS checks, library selections and timed commands.

## Phase 326 Host integration linking

Mac and revision as in [324](#phase-324-verification-baseline), Rust 1.91.0, five build jobs, three test threads, offline with local registry. In separate clean exports run `cargo test --locked -p blue-host --features code-repository,local-control,unified-library` from `rust`. Compare the original 16 executables with a trial that linked seven suites together. Use `--no-run --message-format=json-render-diagnostics` to time build plus linking and select exactly the current executables. This is not a linker-only measurement. Then list all and ignored tests and run ordinary cases. Repeat warm no-run, append a comment in host lib.rs, rebuild with no-run, append a comment to the Blue Live suite, run that focused suite and then run all ordinary cases. The repeated rows use medians of three rounds.

| Cost                                   |    Separate |     Grouped |
| -------------------------------------- | ----------: | ----------: |
| Empty target build (s)                 |      28.998 |      27.907 |
| First ordinary run after discovery (s) |       7.428 |       7.290 |
| Warm no-run (s)                        |       0.063 |       0.059 |
| Host edit and build (s)                |       3.256 |       2.623 |
| Focused Blue Live edit and run (s)     |       0.805 |       1.018 |
| Ordinary after both edits (s)          |      10.853 |       9.563 |
| Integration binaries (bytes)           | 382,203,912 | 253,734,400 |
| Final target (KiB)                     |   1,783,780 |   1,634,628 |

Adopt the reduction in aggregate linking and executable storage while accepting a slower focused Blue Live edit. The trial used an explicit Cargo target list. The final [playback crate](../../../rust/crates/blue-host/tests/playback/main.rs) uses automatic Cargo discovery with a guard for omitted suites. Map `--test <suite> <case>` to `--test playback <suite>::<case>` for its seven modules. The other nine executables remain separate, including process lifecycle tests, loopback transport and the live SQLite peer. [Library interoperability](../../../rust/parity/library-interop.mjs) still selects the current executable from Cargo JSON.

The integrated layout preserved all 297 normalized integration names and ignored flags, plus the new module discovery guard. The playback target passed 10 tests without default features, including the new discovery guard. Live Electron and Rust SQLite interoperability and full `pnpm rust:verify` passed, including 1,033 XML, 652 CSD and 38 host generation comparisons on each target. Independent review checked fixture paths, filter updates and process isolation. Optional hardware and ignored engine cases were compared by discovery only. As with the earlier `blue-data` consolidation in `d5f138880`, shared edits improved while single-suite edits got slower. The host trial saves less because it groups only seven of sixteen executables.

## Phase 327 Optional desktop tests

Retain normal test discovery. In the [Phase 324 Mac export](#phase-324-verification-baseline) a trial put 63 ignored playback cases under `live-engine-tests` and six ignored timing probes under `performance-tests`. These covered the cumulative, Orchestra, rejection, gesture, pan and saved-routing children under `workbench/docking_test/server_playback/clips/session`, audition, Live cells and machines, Generated CSD and Score progress. Keep mixed suites such as the delay and scheduled cases enabled. Guard the associated imports, measurements and test-only graph observer under the same features.

Use `node rust/toolchain.mjs gpui test --locked --bin Blue` with `-- --list` and `-- --list --ignored` before, with default features in the trial and with both enabled. Compare by name and status. Enabled names matched exactly (2,892). Ignored tests went from 272 to 203, then back to the identical 272. Nothing invoked an ignored test. The lean and combined feature configurations passed all-target Clippy (21.55 / 25.08 seconds).

The repeated [one-line test edits](#phase-324-verification-baseline) went from 20.28 / 19.78 s to 18.49 / 17.55 s. After changing the manifest, test compilation without execution took 56.26 s and building both optional features took another 50.68 s. These are rebuilds with cached dependencies. They do not measure clean CI. For this selection two seconds per edit did not justify another feature graph at integration, separate linting and existing explicit filters silently selecting zero tests. No gates or feature-specific commands ship. Keep `#[ignore]`, existing focused commands and the explicit device safeguards.

## Phase 328 Installer dependency reuse

Keep the [release-optimized installer jobs](../../../.github/workflows/desktop-packages.yml) on every covered push and PR, including commit-specific downloads, independent package verification and superseded PR cancellation. The two [baseline Ubuntu jobs](#phase-324-verification-baseline) spent 138 / 131 s on the engine, 58 / 48 s on its isolated client, 58 / 47 s on Java and the manual together and 732 / 601 s building Blue. Both failed before saving the release cache. Keep Maven dependency reuse and build Java and the manual fresh. No separate manual timing or validated complete incremental input set justifies caching rendered documentation.

- Use the pinned vcpkg checkout on the Phase 324 Linux host, an empty archive directory, available source downloads and `VCPKG_BINARY_SOURCES=clear;default,readwrite`. Run `bash apps/blue/packaging/zmq.sh linux-x64` twice, with fresh install trees and the same `VCPKG_DEFAULT_BINARY_CACHE`. Verified client builds took 70 and 1 seconds. The second restored six packages from 1.1 MiB of archives. The engine uses the same archive store with its own triplet. The engine itself still builds and is checked on each run.
- Exercise the Cargo 1.101 layout with a small release graph from the [planner trial](#phase-330-desktop-library-boundaries). On the Mac, use three jobs, incremental compilation and debug info off, `build --locked --release -p blue-render-plan --offline --message-format=json-render-diagnostics`. Move aside the fresh release target, then restore only `release/build/*` excluding `blue-*` to the same location, preserving timestamps. The first invocation reported zero fresh artifacts of 22. The second reused 19 and rebuilt all three Blue crates. Times were 74.91 and 38.99 s with other checks active. This tests path selection on a subset, not the full application or a projected hosted time.
- Use exact keys including runner image, platform, architecture and workflow. [Mutation tests](../../../scripts/validate-release-workflows.test.mjs) guard the two native triplet recipes, manifests, compiler pin, Cargo inputs, project exclusions and absence of fallback keys. No project payload or previously packaged executable is reused.

On Linux a minimal SquashFS with an echo-only AppRun and the checksum-verified [pinned runtime](../../../apps/blue/packaging/appimage-tools.sh) left an extracted tree in the profile under `APPIMAGE_EXTRACT_AND_RUN=1`. Separating runtime scratch left the profile empty. The new launcher restores Blue's temp and runtime directories to the checked profile for verification. The local wrapper simulation exercises the actual launcher script, Python verifier and downloaded-image workflow including direct AppRun. Deliberate writes to HOME, TMPDIR, XDG_RUNTIME_DIR or XDG_STATE_HOME failed both paths.

All 111 workflow checks, 18 workflow test groups, 26 governance tests, shell checks, `pnpm test` and `pnpm lint` passed. Independent review checked the release paths and artifact matrix.

### Hosted installer reuse

Compare the release builds on [e82e03bc9](https://github.com/kunstmusik/blue/actions/runs/52348455814/attempts/1) and [40dad0cc2](https://github.com/kunstmusik/blue/actions/runs/52352709834/attempts/1). Each second job restored both exact keys saved on the same runner image in the first job. Read engine and isolated client seconds from step timestamps, release time from Cargo, and count Cargo `Compiling` lines. These are single observations on hosted runners with source changes.

| Target and installer logs                                                                                                                                                                       | Engine (s) | Client (s) | Cargo release | Compiling lines | Warm vcpkg packages, engine / client |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------: | ---------: | ------------: | --------------: | -----------------------------------: |
| Ubuntu 22.04 [cold](https://github.com/kunstmusik/blue/actions/runs/52348455814/job/161909587305) → [warm](https://github.com/kunstmusik/blue/actions/runs/52352709834/job/161924210586)        |   140 → 52 |     58 → 1 |  12m21 → 3m48 |        553 → 10 |                               36 / 6 |
| Windows Server 2022 [cold](https://github.com/kunstmusik/blue/actions/runs/52348455814/job/161909587192) → [warm](https://github.com/kunstmusik/blue/actions/runs/52352709834/job/161924210707) |  184 → 103 |     33 → 5 |  13m44 → 6m59 |         423 → 4 |                              40 / 10 |

Linux and Windows both rebuilt the four Blue crates, engine, Java distribution and manual. Downloaded EXE, DEB and AppImage sizes and SHA-256 matched GitHub on both revisions. Checked the NSIS archives with 7-Zip. CI silently installed on Windows, checked the shortcut target and compared installed files. Compared Blue, blue-engine, libzmq and version bytes across the two Linux formats per revision. Both revisions passed packaged probes, including project round trip and incompatible engine, and the AppImage and extracted launcher checks on Debian, Fedora and Arch. This covers the installer workflows and isolated probes. Physical devices, interactive desktop use and release signing remain separate.

On these revisions GitHub cancelled the Apple silicon installer jobs before assigning a runner, including the retries. [The second run](https://github.com/kunstmusik/blue/actions/runs/52352709834/attempts/2) also lacked a runner for the separate macOS MIDI job. The macOS desktop suite ran. These two revisions provide no DMG or macOS installer cache measurement.

## Phase 329 Deterministic desktop tests

The two [media import tests](../../../apps/blue/src/workbench/timeline/audio/import/tests.rs) now wait for real contention on a test-private folder mutex. Workers notify once on a failed acquisition while the parent holds the guard. The parent releases the guard before checking notifications and joining. A ten-second timeout is a failure bound. Neither production locking nor the interrupted cleanup and destination checks change.

The five [capture dialog tests](../../../apps/blue/src/workbench/code_repository/capture/tests.rs) exercise a Kit Root, window, real input and disposable profile where needed. They no longer parse a project and mount a Workbench. Keep the full integration tests for dispatch, insertion and the owning project. The process lifecycle, cross-layer Mixer and audio cases and 100-cycle zoom test exercise different behavior and remain separate.

In the first [Mac export](#phase-324-verification-baseline), run `node rust/toolchain.mjs gpui test --locked --bin Blue -- workbench::code_repository:: workbench::timeline::audio::import::tests:: --test-threads=1` on each version. Both runs passed 50 tests with two ignored. Run that executable directly with one test thread five times per set and version. The harness reported these elapsed seconds, excluding build and process launch.

| Filters                                                                                                       | Original                     | Revised                      |
| ------------------------------------------------------------------------------------------------------------- | ---------------------------- | ---------------------------- |
| `workbench::code_repository::capture::tests::`                                                                | 0.30, 0.30, 0.28, 0.29, 0.32 | 0.06, 0.06, 0.06, 0.06, 0.06 |
| `a_folder_removed_before_the_lock_is_made_again` and `finding_and_removing_a_media_folder_exclude_each_other` | 0.45, 0.44, 0.45, 0.44, 0.45 | 0.03, 0.02, 0.02, 0.03, 0.03 |

Other verification ran concurrently. The change removes two fixed 200 ms waits and five unnecessary Workbench setups. The samples do not establish a full-suite speedup.

The integrated macOS `pnpm rust:ui:verify` passed 2,892 tests with 272 ignored, including the 100-cycle test among the passes. Both Clippy scopes and the linked desktop build passed. Independent review confirmed the waiting threads contend on the same lock and that the larger dispatch tests still open the Workbench.

## Phase 330 Desktop library boundaries

Keep [offline command planning](../../../apps/blue/src/engine/offline/command.rs) in the desktop package for now. A disposable extraction made those 16 tests much faster in isolation. Relinking the application tests after the same change still took about 17 seconds, and the unrelated zoom edit showed no consistent advantage.

In the second [Mac export](#phase-324-verification-baseline), first measure the current application. Next make the desktop a resolver 3 workspace with both the app and an unpublished `blue-render-plan` member selected by default. Move the command module and tests to that library, adjust the relative sample fixture, export the required functions and types and import it as `command` in the desktop. The trial depends on `blue-data`, Serde with derive and test-only serde_json. The library graph contained neither GPUI nor blue-host. No portable workspace changes. Compare `--list` and `--list --ignored` for the app and library combined, prefixing library cases with `engine::offline::command::`. All 3,164 names matched, including 272 ignored. A binary-only test job would miss the 16 moved cases.

Use the pinned desktop toolchain and six Cargo jobs with default incremental compilation. Warm the linked app, test targets and each focused selection first. For the first round append a space to the relative override error message and for the second revert it. Run the 16 command tests (`--bin Blue -- engine::offline::command::tests::` or `-p blue-render-plan --lib`), then build the full test executable (`--bin Blue --no-run`) and normal app. Within each round also make or revert the Phase 324 zoom edit, run the one zoom test and rebuild Blue. Seconds per step, in order:

| Step                      | App module    | Separate library |
| ------------------------- | ------------- | ---------------- |
| Edited planner, 16 tests  | 22.87 / 19.81 | 0.64 / 0.87      |
| Subsequent app test build | 0.82 / 0.77   | 17.49 / 17.13    |
| Subsequent linked app     | 6.71 / 6.77   | 7.40 / 7.30      |
| Edited zoom test          | 20.10 / 16.43 | 18.15 / 16.12    |
| Linked app after zoom     | 7.73 / 6.47   | 9.59 / 6.79      |

The planner edit through focused tests, downstream build and link totaled 30.40 / 27.35 s in the app and 25.53 / 25.30 s after extraction. Zoom test and build totals were nearly identical (27.83 / 22.90 s and 27.74 / 22.91 s). Independent review checked the measured steps and all normalized test names.

The first standalone planner test run also took 15.71 s to build its narrower dependency graph. These sequential observations on a shared machine support reconsidering a small library for sustained work inside the planner. Outside that loop, the extra API, separately selected test target and dependency builds outweigh the observed benefit. No new crate, feature selection or license obligation ships.

### Pre-331 dependency patches

On Apple silicon starting from 351dca243, `pnpm rust:ui:test csound::` passed 31 cases including an instrument and UDO under a conditional with no parser recovery. This changes the inspector result for valid guarded definitions without running the source. With ureq 3.5.2 and ureq-proto 0.7.3, `node rust/toolchain.mjs portable test --locked -p blue-host --features unified-library --lib -- manual:: share_transport::` passed 17 cases covering both HTTP callers, including size limits, timeout, cookies and redirects. Blue retains its own read caps and ring provider.

Independent review checked both lockfiles, archive checksums, grammar and HTTP texts. The review clarified the diagnostic change and source terms. The crates.io patches retain MIT or Apache-2.0. Both license inventories matched (149 portable and 905 desktop), and staging and checking notices passed in a disposable directory. No service or Node helper was added. These are local component checks. Full checks follow on the integrated dependency set, with other operating systems and actual installers left to CI.

### Pre-331 GPUI Kit 1.2

On Apple silicon, gpui-kit 1.2.0 on GPUI 0.3.0 initially exposed 23 failing desktop cases. The corrected 25-case run includes cancelling a permission request between press and release, and rejecting Test with a marked Generic Score range while retaining focus and local Undo. The full ordinary `pnpm rust:ui:test` run passed 2,915 with 275 opt-in cases ignored after matching the client frame test to the production Kit root. Independent review also covered checked-row popup navigation, focused checkbox activation, modal ordering, Blue Live focus, Track completion and draft handling. No new Node or service dependency.

Compared the visual-audit ScoreObjectEditorTopComponent captures with the [Electron panel refresh](../desktop-workbench/panel-review.md) at ecbd0b403 using sine.blue, Sine Phrase, dark macOS Retina 2× at 1200 × 768 (100%) and 900 × 650 (120%). Both show the same complete first score line with its line number, Test above it on the right and matching beat placement. The compact transport wraps in both. Rust retains its object name and type, tab controls, gear and syntax colors. Its editor dock is taller at the wide size and starts lower at the constrained size. Neither picture exercises IME input. Composition and permission checks used simulated dispatch. Physical IME and other operating systems remain unverified.

The Kit asset revision and notices are recorded in THIRD_PARTY_NOTICES.md. The ordinary verification on the final graphs is recorded separately.

### Pre-331 native storage and WASM

The portable adapter and its build-only CLI now agree on wasm-bindgen 0.2.131. The independent desktop graph retains its transitive WASM versions. Neither graph adds a Node runtime or a helper. Native storage uses rusqlite 0.44.0 with explicit bundled SQLite 3.55.0, backup and cache features. Checked sibling ordinals fit SQLite integers, and the primary-code mask on the extended error accessor keeps busy, corrupt and invalid-file handling distinct. Library IDs and MCP credentials still use fallible getrandom 0.4.4 calls.

Independent review identified a shared library search incompatibility. On Apple silicon with Rust 1.91, iterating all Unicode scalar values and comparing single-character NFKC output between unicode-normalization 0.1.24 and 0.1.26 found 69 additional mappings. The 0.1.25 tables already add U+A7F1. Node 24.21 uses Unicode 17, while the two Rust endpoints use 16 and 18. This probe does not cover all combinations or locale-specific case folding.

The ordinary blue-host libraries test `finds_persisted_library_names_across_unicode_table_updates` seeds a Unicode 16 search key independently of the writer. The 0.1.26 trial returned zero items for the original name. The retained 0.1.24 pin returned the same item and display name after reopen. The CRUD test also matched fullwidth letters with a decomposed accent. No database rewrite. A future upgrade must address both existing keys and mixed-version clients. This does not resolve pre-existing Unicode differences between runtimes.

Both locked license inventories passed (146 portable, 900 desktop), along with staged notice checks, all 26 governance tests and independent review of the lockfiles, upstream notices and adapter changes. The pinned CLI was built locally. Its build reported future incompatibility in buf_redux and multipart, outside the application dependency graph.

On the retained pins, `pnpm rust:verify` passed on Apple silicon with 2,209 native tests and 318 ignored. For each of Rust native, Node WASM and Chromium WASM the main live comparison passed 69 timing, 1,033 XML, 652 CSD and 636 resource cases. All 77 distinct originals and canonical copies loaded (134 paths). `pnpm rust:libraries:test` passed 22 tests and the live Electron ↔ Rust SQLite comparison, including backup restoration. These checks use disposable databases and simulated or local services. They do not qualify production accounts, physical devices or real-time sound.

The final `pnpm rust:ui:verify` passed formatting, 2,915 ordinary tests (275 ignored), both Clippy configurations with warnings denied and the linked debug desktop build. The macOS test link warned about the compact unwind size limit. Cargo also reported rfd as unused in the test binary, where the production file picker is replaced. Neither warning blocked the build. This round did not run installer, Linux, Windows or physical input checks.

## Phase 337 Workload and audio diagnostics

These are opt-in development measurements on a shared Apple silicon Mac running Darwin 27. No isolated account, controlled thermal environment, performance threshold or release comparison. Both [composition](../../changes/measure-desktop-composition-workloads/tasks.md) and [application audio](../../changes/measure-desktop-audio-lifecycle/tasks.md) measurements remain open under the [215 protocol](#phase-215-desktop-measurement-protocol).

**Headless GPUI.** Run `node rust/toolchain.mjs gpui test --locked --bin Blue -- desktop_generated_ desktop_score_progress_ --ignored --test-threads=1 --nocapture`. Six debug probes passed. The [raw microseconds](desktop-workloads-macos-arm64.csv) cover three workloads, each with three warmups followed by 20 samples per action. The progress probes advanced the playhead without rebuilding the Score. Nearest-rank p50/p95 milliseconds were 1.98/2.19 for dense, 0.89/1.00 for syzygyr and 0.82/1.03 for tapePiece. A range edit through the parked headless frame took 68.64/75.39, 40.53/41.92 and 23.96/25.74 respectively with Generated CSD hidden. Visible totals were 24.41/25.30, 63.79/66.66 and 35.62/36.85. Showing a different view also changes what gets drawn. These intervals do not isolate the cost of generation. The test process peaked at 217,875,320 bytes of footprint. This cannot establish installed memory retention or display latency.

**Fresh engine processes.** After [the Welcome exchange](../../../rust/README.md) in the same environment, run `node rust/parity/welcome-exchange.mjs measure` with the same BLUE_ENGINE_PATH and BLUE_WELCOME_EXCHANGE_DIR, retaining stdout as JSON Lines. Node 26.13.1, engine SHA-256 `ac131ac21595f5199f22ed7aa7e7f1f50c0ce387d37f4fb1f048bb735c15c7b4`, [pinned inputs](../desktop-workbench/evidence.md#phase-332-exchange-the-welcome-composition), 3.5 seconds authored, 44.1 kHz stereo PCM16 and 64-frame blocks. Three warmup and 20 measured pairs per version alternated producer order. [Raw samples](../../../rust/parity/welcome-offline-macos-arm64.csv) record monotonic milliseconds. Spawn to process exit includes Csound initialization and compilation of the prepared CSD. It excludes project generation and PCM verification.

Median audio seconds per second, TypeScript then Rust, were 104.63 and 114.38 on the original, 110.03 and 121.34 after editing. Median cancellation through stage cleanup took 1.059 and 1.001 ms, then 0.928 and 0.930 ms. The first received report meeting the 5% threshold read 5.805%. Buffered reports cannot determine the actual stop frame. Review added a separate check that each interrupted WAV held only a partial payload. All 92 requests including warmups stopped with SIGKILL and left 36,908–41,004 bytes against 617,516 expected. All 92 old files survived and retries matched their verified producer PCM. There were no failed trios. The harness controls staging and deletion. It does not exercise either application's Cancel, direct publication, live onset, replay latency or hardware. No change to the prior Electron cancellation finding.

## Phase 338 Disposable rollback rehearsal

At the Phase 338 harness revision on Apple silicon, both `node rust/parity/library-interop.mjs --rollback` and `pnpm rust:libraries:test` passed, including 22 native integration tests and live Electron TypeScript ↔ Rust SQLite interoperability. See the [repeatable procedure](../../../rust/README.md#rehearse-project-and-library-rollback). Use a new profile and separate legacy location for each role. Only embedded repository clients, the Rust corpus reader and the reference project reader participate. There is no production account or installed application.

1. Import two legacy files as one batch. Check the supported library content and preserve the archive's unresolved XML. Round-trip independent nested Synth definitions with the same display name, the study and its distinct recovery XML through both readers. The study first passes through one Electron save to materialize omitted Mixer identities. Check the clip reference, excerpt and silent stereo WAV. This establishes a normalized baseline.
2. Close both clients. Take a SQLite online backup, verify integrity, foreign keys and schema 2, and record hashes of the backup, original, migration state and companions. Copy project, recovery, legacy, media and synthetic settings separately.
3. Change only a trial store, project and settings. Simulate a newer schema. The native client and reference worker each refuse version 999. Review added assertions after each refusal for schema version, database and migration hashes, and absence of pending WAL data. Leave simulated stale WAL and SHM sentinels with the failed trial.
4. Restore to another clean directory. Check the same library identity, revision, import history, project semantics and file hashes. Re-hash original, backup and failed trial to prove separation. Never overlay a backup on another profile's journal files.

The separate desktop suite passed `competing_windows_preserve_conflicting_edits_for_save_as`, `save_recovery_after_quit_with_a_detached_draft_and_a_competing_window` and `save_recovery_ignores_a_late_picker_reply_after_owner_removal`. The [application comparison](../desktop-workbench/evidence.md#phase-344-competing-save-comparison) covers editor content at two sizes. Repeat native presentation in an isolated account. This rehearsal does not establish retention of arbitrary unresolved project objects, matching real user settings, crash-time journal recovery, installed downgrade, physical media playback or original byte fidelity before normalization. No new dependencies or assets.

## Phase 339 Evidence reconciliation

The [assessment](migration-readiness.md#phase-339-candidate-assessment) covers local changes through `0ac7db6ae`, including the Linux legacy Score workflow correction. The [platform inventory](platforms.md#phase-336-native-audio-verification) distinguishes hosted checks at `e9dc63e0e`, the separate Linux test host and local Apple silicon. This is a readiness decision record only. No changes to permissions, distribution, third-party licenses or release defaults.

- [210](#phase-210-bundled-project-evidence) and the portable comparison cover all 77 distinct originals across 134 paths, both original and canonical XML on native Rust, Node and Chromium. Host-free generation remains at 27 distinct originals. The [260 exchange](../csd-generation/evidence.md#phase-260a-exchange-reviewed-examples) and [desktop audio](../desktop-workbench/evidence.md#phase-260b-desktop-example-audio) address specific examples only.
- [211a](../desktop-workbench/evidence.md#phase-211a-authored-composition-exchange) and [211b](../desktop-workbench/evidence.md#phase-211b-exchanged-composition-audio) cover the earlier authored study and control. The separate [332 study](../desktop-workbench/evidence.md#phase-332-exchange-the-welcome-composition) at `92a409c1c` includes automation and a recording. The live adoption in `e568f48db` was measured for Clips. Mixed Send audio at `7c45c4ee0` covers manual Pre with automated Post. Reversing those roles has model coverage.
- The [212 panel inventory](../desktop-workbench/evidence.md#phase-212a-populated-panel-commands) and [213 simulated input](../desktop-workbench/evidence.md#phase-213-simulated-macos-score-gestures) keep native interaction distinct. Follow-up visual checks at `8863a6e8b`, `c33773eeb`, `cc7703974`, `399107a18` and `dc11c0b26` cover empty SoundFont panels, permission surfaces, Project Defaults, completion and MIDI grouping respectively. Keep direct application evidence separate from renderer-only and GPUI offscreen checks.
- The [214 competing saves](../desktop-workbench/evidence.md#phase-214a-competing-saves-and-recovery) and [retirement checks](../desktop-workbench/evidence.md#phase-337-drain-stalled-library-work) include `ca93ccebc`. The [215 measurement protocol](#phase-215-desktop-measurement-protocol) still requires installed comparisons after [the diagnostic run](#phase-337-workload-and-audio-diagnostics) at `d74253027`. [Rollback](#phase-338-disposable-rollback-rehearsal) at `626af8d1a` tests embedded components only.

Local integration on Apple silicon passed `pnpm rust:ui:verify` (2,920 passed, 280 opt-in tests ignored, both Clippy checks and the build) and `pnpm rust:verify` including native, Node and Chromium parity. The ignored tests require separate evidence. Workflow and governance checks passed. Workspace lint passed with warnings after formatting the parity table and the unchanged SQLite feature list. Independent review corrected the unsigned policy wording, distinguished Linux and Windows MIDI implementation from device verification and checked the Linux test result guard.

## Desktop audit tooling placement

At `54c0b51e1` the [macOS dependency check](https://github.com/kunstmusik/blue/actions/runs/52450563822/job/162255376036) correctly rejected four Electron comparison modules under the GPUI app. The [reference renderer](../../../rust/parity/desktop-audit/renderer.mjs) and its three callers now live with the parity tools. The existing Python typography report remains in the desktop audit directory. No production code, dependencies, notices or shipped content changed.

The [source and package boundary tests](../../../scripts/check-desktop-dependencies.test.mjs) now run in `pnpm test:governance` as well as the existing macOS check. The source guard reproduced the four findings before relocation and passed afterwards. All 35 governance tests passed. On Apple silicon, rerunning Project Defaults, Csound completion and MIDI grouping at 2× produced 24 PNGs identical byte for byte to the prior renderer captures.

## Rust audio in branch CI

The independent Rust workflow was retired in `fcb494cbf`. At `7712a67e8` the desktop callers already shared checks and installer builds. The [earlier audio failure](platforms.md#phase-336-native-audio-verification) was outside those runs. [PR](../../../.github/workflows/pr.yml) and [Develop](../../../.github/workflows/develop.yml) now request the same [acoustic matrix](../../../.github/workflows/audio-clip-correctness.yml) once per run, alongside the existing jobs. Direct audio dispatch remains available. The parent cancels stale PR runs. Pushes keep independent groups. No tag, dependency, license, installer content or publication changes.

Apple silicon ran the workflow’s Unix engine probe and both serial Rust tests with the existing native build, Rust 1.91.0, Csound 7.1.0 and Homebrew libzmq 4.3.5. The Linux test host at published `c764e2990` passed both named tests with its local runtime. These are silent host tests. At `303c03b04`, the [macOS](https://github.com/kunstmusik/blue/actions/runs/52503808033/job/162432158200), [Linux](https://github.com/kunstmusik/blue/actions/runs/52503808033/job/162432158098) and [Windows](https://github.com/kunstmusik/blue/actions/runs/52503808033/job/162432157561) jobs each passed both named Rust cases with the packaging-built client and stock Csound, plus the 25 native Project Audio cases. See [installed Windows loopback](platforms.md#installed-windows-loopback) for the separate installer result.

Local checks passed with actionlint 1.7.9 (workflow syntax and expressions), the workflow validator, 23 workflow tests, 35 governance tests, the parity link check and strict OpenSpec validation. The Unix probe test exercised missing readiness, wrong major version and a nonzero exit with a valid report. Independent review found that a caller could cancel pushes through job concurrency and a second matrix axis could merge targets. Both mutations now fail validation and passed re-review.

## Manual Rust desktop diagnostics

[Performance measurements](../../../.github/workflows/performance.yml) now defaults to the six Phase 337 headless Rust probes. The [test guide](../../../docs/performance-testing.md) explains how to opt into the separate reference jobs. The browser correctness workflow continues to cover the Electron reference. The desktop parity job still exercises Rust WASM in Chromium.

At the change based on `846acc77a`, local actionlint and the [workflow tests](../../../scripts/performance/desktop-workflow.test.mjs) checked manual dispatch, the three runners and exact Cargo arguments. Synthetic CRLF output and a replay of the Phase 337 observations exercised the collection shell. The tests check a 420-sample set, missing and duplicate samples, failed commands and missing test results. Independent review prompted isolating a duplicate without deleting an expected sample. No new dependencies, assets, host permissions or changes to the packaged app. No timing run was requested. Verify the raw logs from a manual dispatch before relying on hosted results. Controlled installed measurements remain open.

## External generator cleanup

At `d933517a2`, [desktop checks](../../../.github/workflows/desktop-checks.yml) selected host library tests on Windows, leaving the [integration test](../../../rust/crates/blue-host/tests/external.rs) outside the filter. The Windows job now requires `powershell_job_owns_descendants_after_shell_exit` by exact name. The fixture uses fixed commands and a disposable working directory. It checks normal output, a descendant start marker, the timeout and absence of late output and temporary files. No project commands, new dependencies, hardware or shipped changes are involved.

The corresponding Unix cases `timeout_and_cancel_kill_process_group_and_cleanup` and `early_shell_exit_keeps_pipe_writers_supervised` passed serially on Apple silicon at `d933517a2` and Ubuntu x86-64 at published `c764e2990` with identical fixture and adapter sources. Both also passed on Apple silicon with `--no-default-features --features physical-midi`. The [Windows host check](https://github.com/kunstmusik/blue/actions/runs/52503808033/job/162432158242) at `303c03b04` separately passed the PowerShell Job Object case.

The local workflow tests simulate successful, failed, ignored, filtered and misnamed output. Independent review identified that depending on the branch-specific Electron reference job could skip all host cases. The validator now rejects that dependency and the regression suite covers it. All 119 workflow checks, 26 workflow tests and 37 governance tests passed.

## Standalone export before the desktop move

At `303c03b04` the [source check](../../../scripts/rust-source-check.mjs) rejected the tracked BlueX7 test module because its parent is named `target`. The export also omitted [the native performance fixture](../../../native/blue-engine/tests/fixtures/project-performance-v1.tsv) and Cargo reported no test target named `objects7`. The missing-fixture check now selects the consolidated `all` test target. The fixture comes from the existing MIT engine scope with its license. The export only admits the exact tracked BlueX7 test file in that module.

A fresh Apple silicon export with the fixes copied 1,878 tracked files, denied checkout access and passed 2,125 portable and host tests and 2,922 desktop tests with 305 and 281 ignored respectively. Both WASM outputs, Clippy, the build and bundle checks passed with the supplied release engine from `9132966a6`. Removing the sine fixture or engine and damaging a notice produced the expected failures. Independent review prompted stricter file type checks in the secondary filesystem scan. Focused rejection probes passed on the revised guard. Repeat the full check after the move.

## Phase 340 Desktop source move

[Develop CI on `303c03b04`](https://github.com/kunstmusik/blue/actions/runs/52503808033) passed all 16 applicable jobs after retrying the three macOS jobs cancelled before allocation. The desktop suites passed 2,905 tests on Linux, 2,853 on Windows and 2,922 on macOS. The downloaded DMG, EXE, DEB and AppImage matched the reported sizes and SHA-256 digests. These results precede the move.

The desktop now lives at [apps/blue](../../../apps/blue/README.md). The tracked tree retained all 838 relative paths and modes. Six files inside the tree changed only to update paths. The Cargo package remains `blue-gpui`, the executable remains `Blue`, and the manifests, lockfiles, application IDs, settings lookup and migration sources are unchanged. Only the desktop manifest location changed in the license inventory. A scan of 564 current desktop Markdown link occurrences resolved every target after correcting the old Inspector link.

Independent review caught two regressions. The old Cargo output directory must remain ignored for upgrades. Both old and new target paths now pass `git check-ignore`. The desktop command guard now covers adjacent shell redirects and grouping, with regression tests including similar sibling names and both path separators. The cross-package run exposed Node's default output limit in the Mixer test's revision capture. All 35 focused tests passed against a 1,133,382-byte diff after bounding that test's Git output at 16 MiB. Larger output still fails explicitly.

The Apple silicon optimized build staged with the local Homebrew libzmq and external libsodium, the release engine from `9132966a6`, Java helper and manual. Staged notices, the Node dependency boundary, startup probe, metadata, open/save/reopen and incompatible engine checks passed. This local rehearsal leaves distribution linking and other platforms to hosted verification.

After the move the isolated export again copied 1,878 files, passed 2,125 portable and host tests and 2,922 desktop tests (305 and 281 ignored), both WASM builds, desktop Clippy and build, debug bundle and missing fixture, engine and notice checks. The full workspace tests, lint, license checks, 119 workflow contracts, 26 workflow tests, 38 governance tests, seven typography tests, parity inventory and OpenSpec checks passed. Compare Mixer measurements with the same capture harness revision because its source participates in the exporter hash.

## Phase 345 Stop and replay diagnostics

Ran the [opt-in desktop test](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs) on Apple silicon, macOS 27.0.1 with the Rust 1.101.0 test profile at `2b5734e24` plus the probe. The [211b study](../../../rust/fixtures/exchange-study.blue) had SHA-256 `3714d0da65fa3d98469181c953836308c18520992209e9323ba305eca49f3b73` before the receiver edits. The release engine digest was `ac131ac21595f5199f22ed7aa7e7f1f50c0ce387d37f4fb1f048bb735c15c7b4` with Csound 7.1 and stereo paced null output at 48 kHz, 64 frames per block. Use the usual silent engine environment with a temporary home, empty CSOUNDRC and temporary working files. Run `node rust/toolchain.mjs gpui test --locked --bin Blue -- desktop_exchange_stop_and_replay --ignored --test-threads=1 --nocapture`.

The [raw observations](exchange-stop-macos-arm64.csv) cover three warmup and twenty measured pairs on the same saved Workbench. All 46 starts reached the first note at frame 12033 using the 215b threshold. Both lanes matched during the first note, with a 440 Hz crossing count and peak near 0.06. Three deterministic tests cover the onset calculation, a one-block capture tolerance against reported progress, excess truncation and nonfinite stereo data.

Stop to observed availability for another Play, milliseconds, with nearest-rank p95

| Attempt       | Observed |          Range |  Median |     p95 |
| ------------- | -------: | -------------: | ------: | ------: |
| First in pair |    20/20 | 48.645–158.429 | 114.759 | 140.049 |
| Replay        |    20/20 | 95.804–160.208 | 118.474 | 145.802 |

The test requests Stop at the first observed position of at least 0.60 seconds. It uses 10 ms real polling with simulated GPUI advancement, then includes click handling, frame draining and roughly 1 ms polling of the generation mutex. Timestamps are monotonic microseconds from the start of the series. PCM streams to temporary storage during the run. After each pass the test requires Stopped, an available generation and valid PCM before starting again. Review tightened the capture length check and corrected the interpretation of the mutex.

This diagnostic does not establish successful process or thread exit, command-to-compile time, wall-clock sample onset, physical latency, concurrent restart or installed app performance. Machine load and power state were uncontrolled. The larger workload, isolated installed comparison, Linux, Windows and device checks remain open under [the controlled protocol](#phase-215-desktop-measurement-protocol). No timing gate or new dependency.

## Phase 346 offline native launcher

Keep [blue-dev](../../../rust/blue-dev.rs) as an optional native development command. It resolves the installed pin for the selected project, checks rustc and Cargo and uses frozen Cargo in the project's own directory. The portable model and host use 1.91.0, the desktop uses 1.101.0. A single root workspace would change the lockfile and profile boundaries. The [instructions](../../../rust/README.md#offline-native-launcher) retain direct Cargo and full verification commands. The launcher adds no Node requirement. The existing export harness uses Node to orchestrate the rehearsal.

On Apple silicon, `node scripts/rust-source-check.mjs --launcher` exported 1,880 tracked working files, built the launcher and passed four unit cases. The clean rehearsal rejected six compiler, rustdoc, directory and runner overrides. Both projects passed check. The portable test `every_suite_is_listed` and the desktop test `reject_ambiguous_grants_and_compile_options_before_loading` each printed an explicit pass. The harness denies checkout fallback and removes the isolated tree on completion. The snapshot preceded the final adjustment to the Output test's polling condition.

Independent review identified Cargo runner and build directory overrides and a misplaced toolchain pin. Rechecks covered those corrections, including mixed-case environment keys. The separate disposable project test also exercised a working directory outside the checkout, paths containing spaces, missing or stale locks and an unavailable compiler. Full packaging and WASM checks remain separate. Repeat on Linux and Windows before expanding support. The launcher neither provisions dependencies nor replaces the existing reference, documentation or release tooling.

## Phase 347 local reassessment

At the desktop and host sources in `d2e3f05bd`, Apple silicon passed the disposable rollback, 22 library tests and live Electron and Rust SQLite comparison. The three desktop recovery tests in [Phase 338](#phase-338-disposable-rollback-rehearsal) passed again. Both Rust `loopback_tcp` cases passed serially with the local release engine, Csound 7.1 and Homebrew libzmq. [Windows host checks](platforms.md#file-identity-checks-to-qualify-on-windows) cross-compiled. No Windows test executed on this Mac.

Desktop verification passed 2,930 ordinary cases with 283 opt-in skips, Clippy in both configurations, formatting and the linked build. The macOS test linker warned that its unwind section exceeded the compact table limit. The portable suite passed native, Node and Chromium comparisons including 1,033 project XML and 652 CSD cases per target. The [native launcher](#phase-346-offline-native-launcher) is a separate developer trial. A fresh integration review checked active paths, workflow wiring and scope statements. It found a stale historical reference to the corrected recording boundary. [The assessment](migration-readiness.md#phase-347-candidate-assessment) separates these local results from the earlier hosted installers.

## Render publication on removable media

At `069fa88c0` the [Electron reference](../../../packages/blue-app/src/main/render-to-disk.ts) publishes a newly selected, absent output with a hard link. That prevents a new file from overwriting a competing writer. The [four publication tests](../../../packages/blue-app/src/main/render-to-disk.test.ts) passed on macOS, including the injected unsupported-link error and cleanup. [exFAT lacks hard links](https://learn.microsoft.com/en-us/windows/win32/fileio/filesystem-functionality-comparison). [Node's exclusive copy](https://nodejs.org/api/fs.html#fscopyfilesyncsrc-dest-mode) rejects an existing destination but can expose a partial file while copying.

[Rust audio publication](../../../apps/blue/src/engine/offline.rs) uses `tempfile` 3.27.0 with `persist_noclobber`. The pinned implementation uses a move without replacement on Windows. On Linux and macOS it first tries a no-replace rename and can fall back to a hard link on specific unsupported syscall or argument errors. [The audio identity check](../../../apps/blue/src/audio_file_version.rs) also requires the captured file identity and modification time to survive publication. The local macOS checks passed for publishing two waves, rolling back a later conflict and protecting competing CSDs. macOS could not create the disposable exFAT image here. Verify successful audio publication, unchanged competitors and cleanup on an actual exFAT volume before claiming support.

## Phase 347 hosted verification

[Develop at `069fa88c0`](https://github.com/kunstmusik/blue/actions/runs/52554488872) exercised the renamed desktop and [all four installer downloads](platforms.md#test-installers-after-the-desktop-move). [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191406) passed 2,930 desktop tests with 283 ignored and the same test linker warning as the local run. [Windows and Linux](../desktop-workbench/evidence.md#phase-341-check-windows-export-identities) passed 2,862 and 2,913 respectively. The [parity job](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191645) accepted all 77 distinct bundled originals and canonical copies across Rust, Node and Chromium.

[Windows](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191625), [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162631052347) and [Linux](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605190966) passed the 25 native Project Audio checks and both Rust loopback cases with stock Csound. Windows passed the four Electron session ownership cases, including refusal of unrelated clients on both sockets. The [separate installed check](platforms.md#installed-windows-loopback) used the engine and DLL from NSIS. The [Windows tasks](../../changes/add-windows-engine-transport/tasks.md) retain independent Rust client rejection and physical playback checks.

All 16 applicable jobs passed on attempt four. Branch policy skipped the reference workspace. GitHub reported Apple silicon runner capacity cancellations before execution. The [macOS host MIDI job](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162668251930) then passed eight cases with two ignored, matching the local run. The MIDI tests did not open physical devices.

## Phase 353 Frozen launcher on Linux

At `5e5482c77` on Ubuntu 24.04 x86-64 with preinstalled toolchains and dependencies, compile [blue-dev](../../../rust/README.md#offline-native-launcher) and its test binary directly with rustc. All four launcher tests passed. From a directory outside the checkout, use the absolute path to the compiled launcher. Rust 1.91.0 passed `portable check` and `portable test every_suite_is_listed`. Rust 1.101.0 passed `gpui build` and `gpui test reject_ambiguous_grants_and_compile_options_before_loading`. The logs contained both named passes. Each Cargo invocation used `--frozen`. The test elapsed times include build directory lock contention and cannot establish warm build cost.

Individual overrides of RUSTC, RUSTDOC, CARGO_BUILD_TARGET_DIR, CARGO_BUILD_BUILD_DIR, RUSTC_WRAPPER and the x86-64 Linux Cargo runner each produced the expected refusal. The launcher sets CARGO_TARGET_DIR itself. A caller value for that separate variable was superseded and the portable check succeeded.

The [Windows trial](#phase-353-windows-launcher-verification) exercises the default desktop graph after native verification. Keep the installed pin, compiler checks and clean configuration requirement. The host job uses different features, so the portable Windows command still needs a provisioned checkout. Keep the [macOS export rehearsal](#phase-346-offline-native-launcher) separate. No desktop dependency, helper service or packaging change.

Independent review checked the Bash working directory, pinned compiler selection, executable placement and named pass check. All 120 workflow checks, 28 validator tests and 38 governance tests passed locally. The validator follows the adjacent Windows cleanup check by pinning the short Bash block, so changing the step requires updating the expectation. The [subsequent Windows run](#phase-353-windows-launcher-verification) passed.

## Phase 354 Linux Stop and replay

At `5e5482c77`, the [exchange lifecycle test](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs) ran on the Ubuntu 24.04.4 x86-64 test host, Intel N100, powersave governor, Rust 1.101.0 test profile. Use the desktop test executable from the [launcher run](#phase-353-frozen-launcher-on-linux) and the exact ignored selector `workbench::offline::tests::authoring::exchange::lifecycle::desktop_exchange_stop_and_replay` with `--ignored --exact --nocapture --test-threads=1`. Use fresh temporary HOME, XDG config, data, cache, verification and legacy library folders and an empty CSOUNDRC. The engine and libzmq came from the [verified AppImage](../desktop-workbench/evidence.md#phase-352-packaged-linux-recovery) with local Csound 7.1.0. The engine SHA-256 was `5ed3958c1b529f9ca145956bb49f8ce78315698a744a4cfaa763da44900dff1a`.

The [raw rows](exchange-stop-linux-x64.csv) contain three warmup and twenty measured Play/replay pairs in serial order. All 46 paced null captures reached the first note at frame 12,033, using [the existing threshold and synthetic recording](#phase-345-stop-and-replay-diagnostics). In milliseconds from simulated Stop to observed generation lock availability, the median and nearest-rank p95 were 56.972 and 94.639 after Play and 59.074 and 99.761 after replay. The two ranges were 46.040–98.911 and 36.100–111.501. The saved project remained clean. Independent review checked the pair order, timestamps, frame counts and distributions. The captures extended 2,368–3,648 frames past the sampled progress. The one-block allowance checks for truncation only.

This measures the GPUI click, frame drain and polling until the next run can acquire the lock. Sample onset is relative to captured audio. Process exit, wall-clock onset, physical output, thermals, installed release timing and the controlled paired comparison remain open. No new timing gates, dependencies or distributed assets.

## Phase 355 Linux composition diagnostics

Use the [Phase 354 host and desktop test executable](#phase-354-linux-stop-and-replay) with filters `desktop_generated_ desktop_score_progress_ --ignored --test-threads=1 --nocapture`. The six [performance workflow](../../../.github/workflows/performance.yml) probes ran serially. The [420 measurements](desktop-workloads-linux-x64.csv) cover steps 4 through 23 after three warmups, with twenty observations in each of 21 series. Each project has simulated Score progress plus range-start edit, Undo and Redo with Generated CSD hidden and visible. No audio ran during these probes.

Median and nearest-rank p95 in milliseconds for progress and the edit alone follow. The median averages the two middle samples. The progress log's p50 uses the lower middle sample.

- Dense, 40 layers and 2,000 objects. Progress 7.880 / 8.077, Score visible 220.271 / 246.398, Generated CSD visible 54.612 / 65.304.
- syzygyr, 10 layers and 333 objects. Progress 5.283 / 6.067, Score visible 100.385 / 120.856, Generated CSD visible 156.823 / 178.355.
- tapePiece, 12 layers and 37 objects. Progress 3.463 / 3.481, Score visible 64.445 / 78.079, Generated CSD visible 80.829 / 120.994.

The same Workbench shows Score first and Generated CSD second. The selected panel and run order both change. For the dense Score edit the mean total was 223.958 ms, including 37.278 ms in the command and 0.013 ms in the pane measurement. Profile the remaining observer and frame work on a release build before changing CSD generation. Independent review checked sample completeness, timing bounds and byte counts across history. These headless test-profile results leave real presentation, input latency, retained memory and launch, open and save measurements outstanding. No performance gate or distribution change.

## Phase 357 Verification scope

The [Develop workflow on `codex/rust-gpui` at `5e5482c77`](https://github.com/kunstmusik/blue/actions/runs/52592670184) passed desktop tests on [Windows](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762228872) (2,876 passed, 279 ignored), [Linux](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762283248) (2,927 passed, 283 ignored) and [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762318444) (2,937 passed, 283 ignored). [Parity](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762318826) accepted all 77 distinct originals and canonical copies at 134 paths in native Rust, Node and Chromium. Both host-free profiles generated for 27 originals.

All three MIDI service simulations and stock Csound jobs passed. The [Windows audio job](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762317960) exercised Rust playback and Clips over authenticated loopback. The [Windows installer job](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762227558) ran the Rust host tests with the installed Blue Engine and libzmq DLL. The Linux AppImage passed the Debian, Fedora and Arch compatibility jobs and a [separate Ubuntu exercise](../desktop-workbench/evidence.md#phase-352-packaged-linux-recovery). The reference workspace was skipped by branch policy.

The [Apple silicon package](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762225904) and [macOS MIDI simulation](https://github.com/kunstmusik/blue/actions/runs/52592670184/job/162762226480) passed on retry after cancellations. The final run had 16 successful jobs and one skipped reference job. The artifact list contained four optimized packages with suffix `5e5482c77299`, a macOS arm64 DMG, Windows x64 EXE and Linux x64 AppImage and DEB. Only the AppImage received the additional interactive recovery exercise.

All three installer logs showed pnpm, Maven and setup vcpkg hits. Both installer-specific release and native archive keys missed and were saved. The packaging workflow is an input to both keys and changed to install ALSA headers since `069fa88c0`. Check reuse on a subsequent run with identical inputs and runner image.

Local work through `67942bc9e` includes the Libraries recovery focus fix, panel and dialog checks, the opt-in volume test and the new Windows workflow step. On Apple silicon, `pnpm rust:ui:verify` passed 2,943 tests with 284 ignored, formatting, Clippy and build. The launcher ran on [Apple silicon](#phase-346-offline-native-launcher) and [Linux](#phase-353-frozen-launcher-on-linux). Local workflow and stub tests passed. The [Windows launcher check](#phase-353-windows-launcher-verification) ran on the following push. The packages at `5e5482c77` predate these changes. The local release workflow checks passed all 120 contracts, 28 validator tests and 38 governance tests. OpenSpec validation, parity links, lint and whitespace checks passed.

## Phase 353 Windows launcher verification

The [Windows Server 2022 job](https://github.com/kunstmusik/blue/actions/runs/52605965356/job/162783633554) at `da39aa7cc` passed the full desktop suite with 2,882 passed and 280 ignored. After that suite, all four directly compiled launcher unit tests passed. From `apps/blue`, `../../rust/target/blue-dev.exe gpui test launch::tests::reject_ambiguous_grants_and_compile_options_before_loading` reported Rust 1.101.0 and frozen Cargo, the exact named test passed, and 3,161 others were filtered out. This verifies the [offline launcher](../../../rust/README.md#offline-native-launcher) for the provisioned desktop graph. The portable Windows graph still requires a separate provisioning test.

The repeat selected the same test executable path but Cargo compiled 17 crates starting with cpufeatures 0.3.2. The test build took 5 min 31 s and the test itself reported 0.00 s. The launcher explicitly sets RUSTC to the verified pinned path and cpufeatures tracks changes to that variable. Check Cargo fingerprint diagnostics on a Windows runner before attributing the rebuild or changing compiler selection. Preserve the pin and override protections.

An offline Apple silicon control used a disposable Cargo package depending only on cpufeatures 0.3.2, with the installed 1.101.0 toolchain bin directory first on PATH. After `cargo build --offline -vv` with RUSTC unset, setting it to the absolute path of the same rustc made Cargo mark cpufeatures dirty with “the env variable RUSTC changed”. Repeating the explicit setting gave a fresh dependency. Removing the setting made it dirty again. This isolates an invalidation mechanism on macOS. The hosted Windows log does not identify the fingerprint reason. Compare consistent compiler environments on Windows while retaining the launcher's rejection of caller overrides.

## Phase 358d Windows portable check and desktop rebuild diagnostic

The [Windows host job](../../../.github/workflows/desktop-checks.yml) now provisions locked dependencies for x86_64-pc-windows-msvc before running `blue-dev.exe portable check`. Its default features include JavaScript, which the host checks with MIDI disabled or enabled explicitly omit. Require the selected portable pin, frozen check for blue-data and blue-host, successful process status and Cargo completion. Keep the existing feature checks and desktop suite independent.

On Apple silicon the same shell step fetched the Windows target dependencies, compiled blue-dev with rustc 1.91.0 under rust/target and reported `[Rust 1.91.0] cargo check --frozen -p blue-data -p blue-host` and a finished dev profile for the Mac host. The [validator tests](../../../scripts/validate-release-workflows.test.mjs) exercise Windows line endings, a different future pin, incorrect features, missing output and a failing process with apparently successful output.

On the desktop repeat, limit fingerprint output to the dirty reason for cpufeatures 0.3.2 and whether RUSTC changed. The isolated Apple silicon example with Cargo 1.101.0 produced `UnitDependencyInfoChanged` and `EnvVarChanged (RUSTC)` through the workflow filter without either variable value. The test still requires the exact launcher case and a passing count. Missing diagnostic output is inconclusive. On the next Windows run, check the portable job duration and the filtered desktop log before changing any compiler selection. The [previous Windows trial](#phase-353-windows-launcher-verification) predates these steps.

At `522dcd196` the [Windows portable launcher](https://github.com/kunstmusik/blue/actions/runs/52620887874/job/162834822324) reported Rust 1.91.0 and `cargo check --frozen -p blue-data -p blue-host` completed in 10.94 seconds after provisioning. The [desktop job](https://github.com/kunstmusik/blue/actions/runs/52620887874/job/162834822238) passed 2,885 tests with 280 ignored and exactly one filtered launcher case. Cargo reported both `UnitDependencyInfoChanged` and `EnvVarChanged (RUSTC)` for cpufeatures 0.3.2 during the 7 min 17 s repeat build. This confirms a compiler environment change, without attributing the entire build cost to a single crate. Next compare the same verified compiler environment from the first build while continuing to reject user overrides.

## Phase 358 installer verification

[Develop at da39aa7cc](https://github.com/kunstmusik/blue/actions/runs/52605965356) produced optimized test installers with suffix `da39aa7cc829`. The original macOS package and stock audio jobs never acquired runners. GitHub reported ARM capacity constraints. Only those two jobs were retried. The [macOS audio retry](https://github.com/kunstmusik/blue/actions/runs/52605965356/job/162804489605) passed both Rust engine tests. The completed run had 16 successful jobs and one reference job skipped by branch policy. The release dependency and native vcpkg caches both restored on all three installer jobs. The times below measure a single Cargo release build on each runner and exclude queueing, other build steps and packaging.

- [Windows Server 2022](https://github.com/kunstmusik/blue/actions/runs/52605965356/job/162783633639) took 7 min 1 s. The EXE installation passed launch, metadata, project round trip and engine mismatch checks. Both Rust playback and Clips tests passed against the installed engine and DLL. The [separate Windows audio job](https://github.com/kunstmusik/blue/actions/runs/52605965356/job/162783633595) also passed.
- [Ubuntu 22.04](https://github.com/kunstmusik/blue/actions/runs/52605965356/job/162783633093) took 3 min 25 s. The DEB and AppImage passed package checks. Debian, Fedora and Arch compatibility jobs passed. The [journal rehearsal](../desktop-workbench/evidence.md#phase-358c-packaged-linux-library-rollback) used an extracted copy.
- [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52605965356/job/162804490288) took 5 min 27 s. The mounted DMG passed all four package checks on retry.

A **separate local Apple silicon rehearsal** used the later desktop at `acc89aab5` including the viewport change. Built with Rust 1.101.0 in release mode, rendered the manual and reused the existing Java distribution, isolated libzmq and release engine from `9132966a676c`. Native source changes between those revisions were confined to a test. The bundle dependency check, read-only DMG mount, signature, payload comparison and four application checks passed. Both paced null loopback tests passed against the staged engine and library. This local image is ad hoc signed. Neither this rehearsal nor the hosted checks qualify physical devices or migration of a production installation.

## Phase 358e Optimized Score comparison

Compare `da39aa7cc` (before) with `522dcd196` (after) using the workload and protocol of the [Apple silicon study](../desktop-workbench/evidence.md#phase-358b-dense-score-controls). The dense workload has 2,000 objects in 40 layers. Both revisions use identical [range edits](../../../apps/blue/src/workbench/generated_test.rs) and [inputs](../../../apps/blue/src/test_support/composition.rs). Rust 1.101.0 compiled the locked release test binaries before sampling. Each machine ran the exact three ignored tests serially in four fresh processes in before, after, after, before order. The [driver](../../../scripts/performance/score-comparison.py) isolates settings and temporary paths, checks the viewport test is present only in the optimized executable, requires named passes and validates generated lengths. Each project and visible panel has three warmups and 20 measured edit, Undo and Redo sequences. The figures below pair first with first and second with second. Times are medians in milliseconds. A slash adds the nearest-rank p95. Totals include observers and the headless frame.

### Linux x86-64

Ubuntu 24.04, Intel N100, powersave governor. Preserve a copy of the [existing release baseline](../desktop-workbench/evidence.md#linux-baseline-for-the-optimized-build) before the fast-forward. Rebuild the optimized test executable with `cargo test --locked --release --bin Blue --no-run -j3`. SHA-256 was `f3cbc2cb7de4ec5a1a0ff86d3054041fc9a1663c30c5943d78ccc81adb33e905` before and `3613d14f8556e37cc18f7fba2f6e7853d66f1015db9f38ffd914abf02572466f` after. Run the driver's measurement and CSV steps on those two copies with apps/blue as the working directory. Both binaries read the same unchanged example files. All 1,440 [observations](score-control-work-linux-x64.csv) had the same generated lengths as the corresponding Apple silicon measurements.

- With Score visible, dense edits went from 128.501 / 144.618 to 42.503 / 49.540 and from 127.783 / 145.655 to 42.611 / 49.497. Undo and Redo medians went from 127.707–129.705 to 42.176–42.687. With Generated CSD visible, dense edit medians moved from 34.857 and 35.371 to 34.002 and 34.678.
- Score-visible syzygyr edits went from 35.415 and 35.954 to 28.331 and 28.683. tapePiece was slower in the same process after the larger studies, from 19.301 and 19.490 to 21.999 and 22.212. The median command component rose from 6.474 and 6.499 to 7.305 and 7.479.
- Invoke each saved executable directly with `--ignored --exact --nocapture --test-threads=1 workbench::generated_test::desktop_generated_tape_piece`, using fresh settings and collecting the 120 tapePiece rows separately from the full suite. Run four fresh processes in after, before, before, after order. The [isolated measurements](score-tape-isolated-linux-x64.csv) matched the same 120 generated lengths in every run. Edit medians were 19.332 and 19.322 before, 19.157 and 19.206 after. The slowdown was specific to the combined runs in this sample. Its cause remains unresolved. Keep project order and process lifetime explicit in future checks.

### Windows Server 2022 x86-64

The [manual Windows run](https://github.com/kunstmusik/blue/actions/runs/52623046965/job/162842174480) at workflow revision `37b8b36c3` used the two pinned source revisions on one AMD runner with four logical processors. Select `windows_score_comparison` in the [performance workflow](../../../.github/workflows/performance.yml), leaving reference collection off. The executable hashes were `f1e68641aba1c3146c022a884a2e113bd5239f058968c8233f2fed9e6ebeacc6` before and `015008dede7367201e1d3e3730e851d0efe0cf10318233c3e6803443deb91a91` after. Verified the [artifact](https://github.com/kunstmusik/blue/actions/runs/52623046965/artifacts/18189204032) SHA-256, all twelve named passes and a byte-for-byte rebuild of the [CSV](score-control-work-windows-x64.csv) from the raw logs. All 1,440 measurements matched the corresponding generated byte counts on Linux and Apple silicon.

- With Score visible, dense edits went from 125.591 / 136.652 to 38.140 / 42.063 and from 122.034 / 128.194 to 43.378 / 46.347. Undo and Redo medians went from 122.713–126.710 to 37.906–43.132. Median command times moved from 3.587 and 3.427 to 3.186 and 3.332, so most of the measured improvement was outside the project command.
- With Generated CSD visible, dense edit medians increased from 33.655 and 30.734 to 36.679 and 32.934. With Score visible, syzygyr improved from 32.487 and 31.867 to 25.860 and 25.443. tapePiece went from 19.229 to 22.296 and from 18.476 to 18.267. Repeat the Generated CSD and small-project cases independently on a controlled Windows machine to separate process history from host variation.

Across the 40 measured Score-visible dense edits per build, pooled medians fell from 128.29 to 42.50 ms on Linux (66.9%) and 124.86 to 40.44 ms on Windows (67.6%). Matched lengths check the workload, not byte identity. The probes measure headless work on these machines. They cannot establish presented frame latency, physical scrolling or installed performance. No timing gates apply.

## Phase 358f Windows test response framing

The [intermediate Windows run](https://github.com/kunstmusik/blue/actions/runs/52621783310/job/162837870480) at `37b8b36c3` reported a connection reset (10054) in the test client waiting for the response to a retired key. The failure did not record how many bytes had arrived. The old reader waited for EOF and retried terminal errors until timeout. The [test client](../../../apps/blue/src/controls/tests.rs) now assembles a complete request before writing, accepts only a complete Content-Length frame and rejects an early reset or EOF. The empty response still requires 401. No server or production client changes.

At `96e11ead0` the [Windows suite](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863585) passed 2,886 tests with 280 ignored, including rotation and fragmented, interrupted, empty and truncated response cases. The desktop launcher then passed the exact named case with 3,165 filtered out. Both cpufeatures dirty reasons repeated and the test build took 4 min 42 s. The [portable launcher](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863326) again selected the pinned 1.91.0 frozen check and finished in 13.01 s. The macOS and Linux focused controls suites each passed 51 tests with two opt-in cases ignored.

### Installer verification at `96e11ead0`

[Develop](https://github.com/kunstmusik/blue/actions/runs/52624439678) published four optimized packages with suffix `96e11ead0da2`. All three jobs restored the Rust release dependency and native vcpkg caches. The following times cover the Cargo release build only. Each platform passed the package probe, metadata, project round trip and incompatible engine checks.

- [Windows x64](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863363) took 6 min 54 s. Both Rust loopback tests passed against the engine and DLL installed from the EXE.
- [Linux x64](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863295) took 2 min 50 s. The DEB and AppImage passed. The AppImage also passed on Debian, Fedora and Arch.
- [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863214) took 5 min 49 s. The DMG passed the mounted application checks.

The Score comparison used release test binaries. Installer checks cover the packaged applications separately.

The workflow finished with 16 successful jobs and one reference job skipped by branch policy. The [macOS MIDI simulation](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162870531824) passed 13 tests with two ignored after a runner capacity cancellation and targeted retry. The stock Csound jobs on [Windows](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863198), [Linux](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846863375) and [macOS](https://github.com/kunstmusik/blue/actions/runs/52624439678/job/162846862727) each passed 25 native tests and both Rust loopback tests. Physical audio and MIDI devices remain unverified by these jobs.

## Phase 358g Windows Generated CSD isolation

The [original Windows study](#windows-server-2022-x86-64) measured a 10.05% increase in the median time to change a dense project's range with Generated CSD visible (32.031 to 35.250 ms). That interval includes the command, preview update, observers and headless frame. The largest increase was in the remaining work after subtracting command and pane time per sample (14.516 to 16.233 ms). The two revisions changed Score control creation and menu handling. They share the same generation and preview code. The original test always exercised Score before activating Generated CSD.

The [Windows Server 2022 repeat](https://github.com/kunstmusik/blue/actions/runs/52638059073/job/162892611464) used the [panel order protocol](../../changes/measure-desktop-composition-workloads/design.md#windows-generated-csd-isolation) at `95ce095b8` with release builds of A (`da39aa7cc`) and B (`522dcd196`), Rust 1.101.0 and four logical processors. This AMD runner was family 25 model 17. The earlier runner was family 26 model 2. Compare revisions within each run. The same ignored test was instrumented in both checkouts to verify both panel states and optionally skip the preceding 69 Score actions. Both paths initially open Score. The direct path switches immediately. The other path carries the earlier edits, history and allocations into the Generated CSD phase.

The [archive](https://github.com/kunstmusik/blue/actions/runs/52638059073/artifacts/18197205544) matched SHA-256 `0b23718f4c366cacdc0b5e24b38626db79c0412a84238d999bf602540fa06d9f`. All ten CSVs rebuilt byte for byte from 40 fresh processes. The [combined samples](score-panel-order-windows-x64.csv) retain each series in execution order with four labeled runs per row. The order column records A and B chronology. Within each build the first occurrence is run 1 and the second is run 2. All 4,800 generated lengths matched the original Windows data for the corresponding workload. This checks workload size only.

Pooled range edit times in milliseconds, with nearest-rank p95. Each isolated dense condition has eight before/after pairs. Each process contributes 20 measured edits after three warmup sequences.

| Visible panel and preceding work   | Edits per build | Median A | Median B |  p95 A | p95 B |
| ---------------------------------- | --------------: | -------: | -------: | -----: | ----: |
| Generated CSD immediately          |             160 |    38.11 |    38.20 |  40.41 | 40.83 |
| Generated CSD after Score exercise |             160 |    38.34 |    38.32 |  40.92 | 41.65 |
| Generated CSD in full suite        |              40 |    38.48 |    38.72 |  40.90 | 42.05 |
| Score in isolated dense exercise   |             160 |   128.62 |    37.59 | 132.29 | 42.96 |

The original slowdown did not repeat. The median paired change in process medians was +0.037 ms direct and +0.057 ms after Score. For command, pane and remaining work respectively, the direct changes were +0.118, −0.123 and −0.124 ms and the changes after Score were +0.012, +0.011 and −0.027 ms. Compute each median independently. Undo and Redo medians with Generated CSD visible fell by 0.7–1.7% in the isolated conditions. The small increases in edit p95 and the original host-specific observation remain unexplained. Score-visible edits improved in all eight pairs (70.8% lower pooled median).

The tapePiece Score control changed direction between the suite (19.92 to 19.40 ms) and a fresh process (19.62 to 20.01 ms). Its two isolated pairs also differed in direction. Retain the viewport optimization. These results do not justify a runtime change. If a slowdown recurs on a dedicated Windows machine, time parsing, editor replacement and deferred frame work separately and compare on that same machine. Installed presentation and physical input latency remain open.

## Phase 353 Windows compiler alignment

On [Windows at 95ce095b8](https://github.com/kunstmusik/blue/actions/runs/52638059642/job/162892607690), the warm filtered desktop test built for another 4 min 26 s. Cargo reported a changed RUSTC for cpufeatures 0.3.2. The Windows desktop job now derives the compiler from the desktop pin and rustup sysroot before building. The launcher must reject that explicit override before the workflow unsets it and invokes the original frozen test. No changes to the launcher, feature sets, full suite or release packages.

[Workflow checks](../../../scripts/validate-release-workflows.test.mjs) cover step order, native path assembly, spaces, CRLF, mismatched versions, invalid roots and inherited overrides. On [Windows Server 2022 at 12cf0a63d](https://github.com/kunstmusik/blue/actions/runs/52651355512/job/162937145279) the native compiler rejection passed, the full desktop suite passed 2,886 with 280 ignored, and the exact frozen launcher test passed with no repeated compilation. Cargo reported 0.72 s for that final test build, down from 4 min 26 s. Cache performance remains diagnostic.

## Phase 354 desktop render and startup

On Mac15,6, macOS 27.0.1 arm64, use the Rust 1.101.0 desktop test profile with BLUE_ENGINE_PATH pointing to the local release engine (SHA-256 `ac131ac21595f5199f22ed7aa7e7f1f50c0ce387d37f4fb1f048bb735c15c7b4`) and BLUE_ZMQ_LIBRARY to Homebrew libzmq. Use the private roots described in [Linux Stop and replay](#phase-354-linux-stop-and-replay). Run the test executable from apps/blue with `::exchange::lifecycle::desktop_exchange_ ::exchange::exchanged_study_stop_replay_cancel_and_retry --ignored --test-threads=1 --nocapture`. All three passed. The [diagnostics](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs) paired three warmups and 20 measurements each. Host load included concurrent development builds. No timing gates.

[Playback rows](exchange-macos-arm64-startup.csv) join the startup and Stop records by phase, pair, pass and command time. Median / nearest-rank p95 milliseconds for Play then replay were 31.160 / 47.144 and 28.854 / 61.716 until preparation no longer showed, 205.362 / 390.002 and 181.742 / 477.740 to first observed positive progress, and 104.796 / 202.976 and 110.472 / 160.455 from Stop to generation lock availability. All 46 paced null recordings crossed the threshold at frame 12,033. The slowest first progress took 1,049.147 ms. These observations include GPUI dispatch and polling. Engine compile completion, sample onset on a wall clock, process exit and physical latency remain open.

[Disk rows](exchange-macos-arm64-disk.csv) use independent monotonic microseconds. All 23 competing destinations survived late Cancel with staging cleared. Median / p95 Cancel through observed worker release was 40.067 / 62.357 ms. Retry through observed WAV publication was 153.209 / 162.514 ms. Each retry verified 192,064 stereo frames at 48 kHz, giving median throughput 26.117 audio seconds per second (range 23.943–27.894). Each pair verified the saved project, clean history position and empty output folder after removal of the test WAV. Cancellation was at a fixed pre-publication barrier. It excludes interruption during synthesis. Keep the [5% engine boundary](#phase-215-desktop-measurement-protocol), actual picker and installed app separate.

## Phase 355 fresh packaged Linux sessions

Use the [workload script](../../../scripts/performance/linux-packaged-workload.py) at `e18c7bda1` with an absolute extracted AppRun path on the Ubuntu 24.04 x86-64 Intel N100 test host. The release AppImage from `95ce095b8` (artifact 18194786301) had SHA-256 `092d6bec2261e21fb53e15aeeeb76a1673bc97ffd60c77bf29835b1e5c876195`, executable `efabb4ec4943e0d048eed4927e55cb0dc4b8ae06edcc0df1123f6595f9656b6f`. Used Python 3.12.3, Xvfb 1200 × 900, xdotool, private session bus, Mesa software Vulkan, independent empty profiles and digest-checked sine.blue copies. An initial run at `ceb65997b` completed four trials and failed the fifth on teardown with a disconnect traversing gvfs. Its saved result showed Quit completed. Kept the failure separate. Now wait for private mounts to retire before removing the profile.

All [five fresh launches](packaged-linux-355.csv) passed after the change. Relative to process start the median project title appeared at 242.163 ms and the first dirty title at 282.812 ms. The median time from dispatch to observed title change was 34.336 ms for Add Marker, 1,101.857 ms for Undo, 57.174 ms for Redo, 47.700 ms for Save and 50.976 ms for Close Project. Each Save retained the original phrase and one Marker 1 at zero. The first Undo consistently took over a second. Three follow-up probes inserted a three-second wait immediately before Add Marker. Undo took 328.445, 327.864 and 328.414 ms. With the same pause instead placed immediately after the marker command, Undo took 44.731, 50.625 and 61.305 ms. Omitting Undo and Redo and immediately saving the marker took 1,117.478, 1,125.474 and 1,214.658 ms. These separate controls suggest a delay after the first edit shared by multiple commands. Time first paint and queued work on a machine with native graphics before changing history.

Each sample observed only Blue. Median RSS at project title, Save and five seconds after Close Project was 182,484, 230,772 and 231,260 KiB. The retained sample equaled the sampled peak on each launch. Polling includes X11 and input overhead, misses brief processes and samples shared pages per process. Five launches with uncontrolled OS caching are descriptive. This does not measure displayed frames, steady-state memory growth, a system installation or the full paired study.

## Desktop verification across phases 348–356

At `ddb62a779` the Linux desktop verification passed 2,943 ordinary tests, both Clippy configurations and a linked build. The same desktop Rust sources passed 2,953 ordinary tests, both configurations and a linked build on macOS. Each left 287 opt-in tests out. Windows ran the [new navigation and popup checks](https://github.com/kunstmusik/blue/actions/runs/52653782020/job/162945152983) in its 2,892 passing ordinary tests. The last filtered launcher builds took 0.89 s there and [0.52 s on the repeat](https://github.com/kunstmusik/blue/actions/runs/52654346301/job/162947025503). Earlier Linux, Windows and macOS installers at [12cf0a63d](https://github.com/kunstmusik/blue/actions/runs/52651355512) restored release and native dependency caches and passed startup, metadata, project and engine mismatch probes. Separate macOS checks were cancelled waiting for runners. Treat individual job results independently.

The Linux integration repeated the three [Phase 354 diagnostics](#phase-354-desktop-render-and-startup) and four [reviewed examples](../desktop-workbench/evidence.md#phase-356-score-examples) serially on the [same N100 host](#phase-354-linux-stop-and-replay) using the extracted `95ce095b8` engine (SHA-256 `391fd5722a8f2d4e29f985ec9fa5b6ef7eaa11ecb5e4d4a153cdb8b65e0a80b2`), packaged libzmq and local Csound. All seven passed. Comparing the Linux and macOS example logs showed matching WAV lengths and channel RMS. The tests check per-run length and level changes. The raw tables below cover the separate lifecycle probes. No device audio, project scripts or live input were involved.

- All 46 [playback captures](exchange-linux-x64-startup.csv) crossed at frame 12,033. After three warmups, median Play and replay to observed positive progress took 142.285 and 141.166 ms. Stop to observed availability took 53.378 and 84.975 ms.
- All 23 [late cancellation and retry pairs](exchange-linux-x64-disk.csv) preserved competing files and verified 192,064 stereo frames each. After warmups the median and nearest-rank p95 were 67.774 and 70.152 ms through cleanup, 95.426 and 100.373 ms through retry publication. Median throughput was 41.931 audio seconds per second. The machines used different engine binaries and load conditions. This is a functional repeat with diagnostic timing, unsuitable for ranking platforms.

Independent review tightened focus movement, popup containment and dismissal, journal controls, mount teardown and disk ownership checks. No runtime dependencies, shipped resources, grants or licensing inventories changed. The review covered new opt-in Python test tools and the hosted PowerShell step. Native presentation, real device timing, physical storage and the controlled paired comparisons remain open.

The [Phase 348 Windows test](platforms.md#phase-348-wav-publication-on-disposable-storage) found a separate runtime problem. After two error 87 results the [export fix](../desktop-workbench/evidence.md#phase-348-windows-exfat-export) passed on the hosted exFAT image. At `12a64f8a7` the Windows suite passed 2,892 ordinary tests and the frozen test build took 0.67 s. [Linux](https://github.com/kunstmusik/blue/actions/runs/52659767202/job/162964868397) and [Windows](https://github.com/kunstmusik/blue/actions/runs/52659767202/job/162964868609) installers restored both dependency caches and passed all four package probes. Linux repeated the full 2,943-test desktop verification. The macOS desktop suite passed 2,953 during integration and the expanded selected-volume case passed separately. The Windows host cross-target Clippy check and workspace tests passed. The runtime correction uses existing Windows libraries and adds no packaged dependency.

## Phase 364 Layout persistence

At a3007018a both stores implemented regular-file checks, 256 KiB bounded reads and atomic replacement. The shared layout_storage module now swaps a fixed batch under a lock before writing outside it. Each profile keeps its latest pending snapshot. Close wakes waiters and rejects later saves. The window store and panel store still have independent revision checks, publication results and workers.

On macOS arm64, 83 focused GPUI tests passed for layout storage, window layout, preferences, warnings, quit, preview resizing and related workers. Cases include edits during publication, independent reinstall, quit drains, failed replacement, recovery and poison. Three queue tests moved from `workbench::preferences::storage::tests` to `layout_storage::tests` with unchanged function names. Discovery grew from 3,278 to 3,280 with two new tests and identical 287 ignored IDs. Astra High review cleared the slot mapping, reporting, shutdown and license scope. No dependency, Node helper, file format or UI change.

## Phase 365 Dynamic Mixer contracts

At bf9e134c3 seven predictions in engine/live/mixer.rs and one in mixer/dependency.rs passed literal capacities to resolve_dynamic. They now share a typed preview. Seven clone the proposal and one already owns a disposable copy. Only two identical manual control comparisons were combined. Bootstrap uses exact startup counts and the dependency, gate and parallel-origin proofs have different authority. The portable candidate exposes ceilings for 256 strips including Master and 1,024 Send addresses. The host checks these against the wire format and still validates each reply, resolves against negotiated capacities and publishes only confirmed owners.

On macOS arm64, 204 portable Mixer tests and 68 host Mixer tests passed. Both opt-in libzmq tests passed for lost replies, exact recovery and Undo. The desktop selection passed 292 tests with 13 opt-in cases. The new test proves that prediction leaves a pending candidate usable and a smaller session can still refuse it. A status test rejects inflated capacities even with a small graph. Discovery gained one desktop case and retained all 287 ignored IDs. Astra High review cleared all eight sites, ownership and wire checks. No change to licenses, helpers or packaged dependencies.

Before and after the refactor, all five targeted live cases passed against the release Blue Engine, libzmq and Csound 7 on paced null audio. The cases exercise a refused Send followed by recovery, independent inserts across Sends and Subchannels, a held stereo Score during Send copying and Undo/Redo, Subchannel level and balance automation and a ringing delay moved across a Send. These are signal and receipt checks without speakers. The other eight selected opt-in cases stayed outside this run. Full `pnpm rust:verify` passed including native, Node WASM, Chromium and live TypeScript comparisons.

## Phase 366 Launcher responsibilities

The launcher retains shared session state and status. Admission, player coordination, preparation and worker dispatch now live in adjacent modules. Refresh owns its barrier predicate. The independent Astra High comparison of 110 functions found no behavioral changes after accounting for module qualifiers and visibility. The first compile identified two test imports that needed to follow their helpers. The corrected build preserved all 3,281 desktop test IDs including all 287 ignored cases.

On macOS arm64 `pnpm rust:ui:test --bin Blue -- engine::server::launcher:: launcher_ handoff` passed 99 tests with 14 ignored. The ten opt-in launcher cases also passed against the release engine on paced null audio. They cover shared playback, handoff, refresh and session continuity without physical devices. The round’s full desktop check follows the Workbench change. Existing license scope, dependencies and notices are unchanged.

## Phase 367 Desktop and host test suites

Moved 91 test declarations to adjacent tests.rs modules in project session, examples, engine server, file dialog, Mixer routing and Clips. The independent review compared the parent files, resolved all 22 fixture includes and checked raw strings, guarded source and CI names. Only the test module declarations changed in the six parents. Production macOS continues to use rfd. No licensing or package changes.

On macOS arm64 the sorted `--list` and `--ignored --list` IDs matched before and after for all 3,281 desktop cases (287 ignored) and 433 host library cases (100 ignored, with code-repository, local-control and unified-library). The desktop filters project::session, workbench::files::examples, engine::server::tests and file_dialog passed 66 tests with four ignored including successful source guard checks. The host engine::unix:: selection passed 127 with 90 ignored. Full integration follows the module and lifecycle changes.

## Phase 368 Cross-platform engine session

The private engine::unix module is now engine::session. Public exports, transport selection and shutdown behavior stay the same. POSIX and Windows leaves hold existing launch identity, diagnostics and child termination code. The test peer subprocess and Windows workflow selectors use the new module. Independent review compared the 44 original files, the child and Drop bodies, visibility and workflow checks. A Unix test needed its own Read import after extraction. Review also redirected the snapshot test link to the suite moved in Phase 367. No dependency, distribution or license changes.

On macOS arm64 compare `--list` and `--ignored --list` in the Phase 367 feature configuration. Only the 217 session names changed, 90 of them ignored. All 433 host names including 100 ignored matched after replacing the module prefix. The ordinary session filter passed 127 cases. `pnpm test`, release workflow validation, 33 validator tests and 39 governance tests passed. `cargo check --locked --target x86_64-pc-windows-msvc -p blue-host --lib --tests --no-default-features --features physical-midi` passed under the pinned portable toolchain. This checks Windows compilation. Running those three named cleanup tests on Windows remains with CI.

All 90 ignored session tests passed separately with `--ignored --test-threads=1 engine::session::`, the local ZeroMQ library and release engine. These exercised the exact scripted peer selector, loopback transport, startup recovery, process teardown, receipt handling and failed performance. Review also confirmed the four corrected desktop test links. Cross-workspace integration results follow in Phase 369.

## Phase 369 Workbench audio lookup ownership

Each Workbench owns two independent cancellation slots, one for AudioFile selection and one for missing-audio discovery. Replacement cancels only a request of the same kind. A matching completion releases ownership without cancelling a token handed to a repair dialog. Retirement and drop cancel outstanding work. Startup coordination, prompts, playback, job permissions and file staging retain their separate owners.

Review identified two inherited gaps. An unavailable detached frame could leave its finished browse token installed. A worker could outlive a replaced audio grant even when the next grant had the same path. Browse and shared Track and Clips imports now retain the original revocation flag and check the grant before publication. Copy staging checks access before entering the project destination and while copying and comparing data. External source selection keeps its separate one-use authority. The same-folder regression replaces a grant while the path prompt is parked. Tests also cover an invalidated unadopted copy, abandoned replies, simultaneous lookups and retirement. An initial build during the correction found a conflicting borrow across a view update. The capture now owns its root and grant before that update. Re-review cleared the corrections and the interactions with Phases 364–368. No dependency or licensing changes.

On macOS arm64 the focused audio_lookups, missing_audio, audio_file_, timeline::audio::import::, import_grant and clips::files_drop filters passed 37 tests together. The full `pnpm rust:verify` passed on the integrated portable graph, including native, Node and Chromium comparisons. `pnpm rust:libraries:test` passed the live SQLite and rollback checks. The Linux x86_64 host library and tests cross-checked with no default features. `pnpm lint` passed. The final `pnpm rust:ui:verify` passed formatting, 2,998 ordinary tests, both Clippy passes and a linked Blue binary. Four new cases and no losses, with the same 287 opt-in tests ignored. The existing macOS linker unwind warning and test manifest rfd warning remain. Native hardware and Windows or Linux runtime behavior were not exercised.

## Phase 370 Disposable desktop session crate trial

Keep the current desktop package. The [earlier planner trial](#phase-330-desktop-library-boundaries) also found that the isolated feedback loop was much faster. Here the 23 focused cases ran in 1.10–1.44 seconds after a meter edit, but the next desktop test link consumed most of the saving. A whole edit through desktop test and app builds took 40.93 and 30.68 seconds in Blue versus 38.88 and 30.71 seconds in the trial. These observations do not justify the extra API and test configuration. No production library, manifest, dependency, notice or package identity change.

### Trial boundary

Use a disposable `git archive` of `f0bdc5f86`. Compare the current desktop with a resolver 3 workspace under apps/blue selecting both the app and an unpublished blue-session-trial member by default. Move history.rs, history/retention.rs and engine/meter.rs into that member, retaining the history and engine::meter namespaces. Re-import the modules where the binary declared them and adjust the Sine and automation fixtures. Keep the existing GPL scope. Use the existing blue-data, serde_json and blue-host dependencies, disabling host defaults and enabling code-repository. The latter exposes sha256_hex and pulls in roxmltree, rusqlite and sha2. The isolated Cargo tree contained no GPUI. The lockfile changed only for the local member.

This tests retained history, branching, eviction, reset consent and the meter pass state machines for identity, invalidation, packet decoding and peak transfer. Player still owns performances and cancellation. Playback snapshots supply pass identity and layout. GPUI schedules observation and presents readings. Pulling those callers into the trial would mix UI scheduling with the measured boundary. The experiment widened 66 restricted declarations (31 history, nine retention, 26 meter). Four test hooks and the test-only Clone implementation for MeterFrame required a test-support feature on the app’s development dependency. Independent review caught both the derive and the host feature dependency before the first trial build. A production design would need a narrower API.

### Reproduction and observations

Apple silicon Mac15,6, macOS arm64, Rust and Cargo 1.101.0, Node 24.21.0, six Cargo jobs, three test threads, existing downloads and default dev incremental settings. Use `node rust/toolchain.mjs gpui` for each Cargo invocation and time the whole command with a monotonic clock. Compare the same export path sequentially with empty desktop targets. No cache flush. Build `--locked --bin Blue` twice, link all test targets with `test --locked --no-run`, list all and ignored cases separately and read test executable sizes from Cargo JSON. Prime the 23 exact meter and history tests and the single zoom test. The first isolated run took 17.13 seconds because it built a second feature variant. A reporting error after the first baseline edit interrupted timing. Discard that timing. In both configurations warm up with the extra edit, reset the source and rebuild the focused suite and application before measuring.

Change the meter MAX_KEY_LEN literal from 42 to 42_usize, then revert it in the second round. For each change run the 23 cases via `test --locked --bin Blue` or `test --locked -p blue-session-trial --lib` with exact names. Then run `test --locked --bin Blue --no-run` and `build --locked --bin Blue`. Within each round make or revert the zoom default edit from Self(100) to Self(100_u16), run zoom::preferences::tests::valid_levels_and_steps exactly and build Blue. Cargo logs and inode and modification times confirmed Blue’s test executable changed during baseline meter focus, during the later trial desktop test link and during all zoom edits. Every normal app rebuild replaced the executable.

| Seconds per operation                              |    Current app |          Trial |
| -------------------------------------------------- | -------------: | -------------: |
| Clean linked app, first pair then reverse order    | 215.34 / 98.08 | 99.74 / 105.83 |
| Immediate warm app repeat                          |    1.02 / 0.79 |    0.82 / 0.94 |
| First test build after app                         |         201.51 |         113.60 |
| Warm focused suite                                 |           0.49 |           0.26 |
| Meter edit / revert, focused suite                 |  27.98 / 22.27 |    1.10 / 1.44 |
| Following desktop test build                       |    3.33 / 0.81 |  26.88 / 17.83 |
| Following app build                                |    9.62 / 7.60 |  10.90 / 11.44 |
| Zoom edit / revert, focused test                   |  27.12 / 23.91 |  24.38 / 20.18 |
| Following app build                                |    9.93 / 8.82 |    7.77 / 7.75 |
| Full `node rust/dev.mjs ui-verify` after the edits |         146.52 |         117.99 |

The repeat used a new empty target for the trial first and then the baseline. The apparent clean-build advantage reversed. The baseline alone ranged from 98 to 215 seconds, so there is no reliable clean-build win here. The first test builds and full checks each have one observation per configuration. Treat timings as local diagnostics. Neither CI nor audio performance was measured.

All 3,285 sorted discovery names and the 287 ignored names matched across checkout, baseline and combined trial. Both full checks passed formatting, tests, both Clippy passes and a linked app. The baseline ran 2,998 ordinary cases. The trial ran 2,975 in Blue and 23 in the library. A binary-only job would omit those 23. Default test executables totaled 348,712,560 bytes in the baseline and 372,692,832 in the trial (348,922,112 plus 23,770,720). The separate isolated test executable was another 23,675,776 bytes. Desktop target size after verification was 6,330,184 versus 6,987,448 KiB, including the extra feature variant. Review confirmed the discovery mapping, link order and recovered measurement sequence. The disposable builds and source exports were removed.

## Phase 372 First edit latency

Three fresh Phase 355 workload runs on the Ubuntu N100 software Vulkan host repeated the delay. The extracted executable SHA-256 was `efabb4ec4943e0d048eed4927e55cb0dc4b8ae06edcc0df1123f6595f9656b6f`. Add Marker dispatch to dirty title took 35.176, 37.512 and 35.292 ms. Immediate Undo took 1152.925, 1100.421 and 1088.732 ms. Subsequent Save took 46.576, 47.429 and 49.581 ms. All three exited cleanly. These are title observations. The Workbench updates its title before the next draw, so the interval can include earlier work.

The [opt-in workload](../../../scripts/performance/linux-packaged-workload.py) pairs each immediate command with a fresh and reused private Mesa cache and samples framebuffer and CPU separately. Seven deterministic checks cover this extension. The host XWD has a 160-byte header, 256 color entries and 4,800 bytes per row. Reject incompatible masks and count recognized payloads separately from index files. A populated cache is insufficient evidence of a cache hit. Use the [predeclared comparison](../../changes/measure-desktop-composition-workloads/design.md#phase-372-first-edit).

The [20 instrumented launches](phase372-mesa.jsonl) used the Phase 375 installed 1a0534d9c660 executable with Mesa software Vulkan and 1200×900 Xvfb. Run `python3 -I scripts/performance/linux-packaged-workload.py /absolute/opt/blue-test/Blue --paired-mesa --after-marker undo --count 5`, then repeat with save. Each pair used fresh Blue profiles. Each second launch reused the first launch’s private Mesa directory. Every launch found 28 shader payloads totalling 72,390 bytes after exit. All project and teardown checks passed.

| Immediate command | Command to title, empty / reused (ms) | Add Marker through command, empty / reused (ms) |
| ----------------- | ------------------------------------: | ----------------------------------------------: |
| Undo              |                         1087.3 / 50.6 |                                  1130.6 / 100.0 |
| Save              |                         1108.9 / 48.9 |                                   1200.8 / 95.9 |

These are medians of five per condition. Two empty-cache Save trials spent much of the interval before the first dirty title. Combined time still exceeded 1.14 s in every empty-cache Save trial. The main thread gained at most one 10 ms CPU tick during sampled portions of the cold command waits, while the process gained 31–115 ticks. The first sample containing marker-colored pixels began 29.6–37.2 ms after the dirty title with reuse, compared with 323–1188 ms without. This timing is consistent with costly first rendering on software Vulkan. It cannot locate a specific shader or fence. The cache condition always ran second, and framebuffer samples do not prove presentation. Keep Undo and Save semantics intact. Recheck on native graphics before considering prewarming.

## Phase 375 Installed Linux rollback

On the Ubuntu x86-64 host, used two published blue-test packages. The table gives the GitHub Actions artifact ID and SHA-256 of the unpacked Debian package.

| Revision     | Artifact    | Debian SHA-256                                                     |
| ------------ | ----------- | ------------------------------------------------------------------ |
| 12a64f8a7b78 | 18202239685 | `0e88c2d9768ec248aa60e34414291b6f45a6a9d5324f8b79aaede800f88da6a6` |
| 1a0534d9c660 | 18211540031 | `f475102143a0075c968b51605ceb6d868777c0267eeae823379c3cf328c4db6c` |

Checked the trusted package control contents before installation. Installed previous → current → previous using dpkg with `--root` in one disposable user directory and an independent package database. Used `--force-not-root --force-depends` because the private database had no system packages. No administrator installation or dependency resolution claim. At each step dpkg-query returned the expected version and a recursive diff of opt/blue-test against the matching separate installation was empty. Both executables resolved their shared libraries on the host.

[Rollback verification](../../../scripts/performance/linux-packaged-rollback.py) accepts those installed binaries and extracted AppRun launchers. Its migration check observes the live database and lease after the startup coordinator closes. Two deterministic tests cover delayed completion, missing payload and duplicate imports. The separate live Electron and Rust SQLite comparison and disposable profile rollback passed on macOS. Keep desktop picker, administrator installation and native recovery on other platforms separate.

On the same host, ran `python3 -I scripts/performance/linux-packaged-rollback.py /old/opt/blue-test/Blue /new/opt/blue-test/Blue` from 7f60e5222 with Xvfb, a separate session bus and the software Vulkan driver. The [recorded run](phase375-rollback.jsonl) matched the installed executable hashes. The checksum-protected snapshot matched the sibling XML after an abrupt exit. The previous version opened a separate copy with its media, accepted a marker edit and returned to the savepoint. The original, sibling, snapshot and media stayed intact.

The current, previous and current launches of a new library profile produced one completed automatic import with the same unsupported item bytes, identities and legacy source. A separate profile preserved all six nodes including a committed edit in a 20,632-byte WAL. The main-file-only control and restored initial backup had five nodes. Both backups were unchanged. The driver injects a layout and synthetic folder transactions. It does not automate a native picker or interactive library editing.

## Phase 376 Sustained desktop workloads

Ran the [Phase 354 desktop protocol](#phase-354-desktop-render-and-startup) on Apple silicon with a temporary home, empty CSOUNDRC, private profile, Csound and the local release engine. All three opt-in cases passed. Each series retained three warmup pairs and 20 measured pairs. The test executable recorded 97,763,328 bytes maximum resident set size with macOS time -l. This is a high-water observation and does not measure the live child total or a leak.

[Startup](phase376-startup.csv) and [Stop](phase376-ok.csv) share command timestamps. All 46 paced null recordings crossed the threshold at frame 12,033. Median and nearest-rank p95 in milliseconds follow.

| Operation                         | Play median | Play p95 | Replay median | Replay p95 |
| --------------------------------- | ----------: | -------: | ------------: | ---------: |
| Preparation indicator clears      |       15.96 |    21.23 |         15.16 |      17.03 |
| First observed progress           |      178.47 |   200.11 |        169.42 |     196.93 |
| Stop to available generation lock |      118.74 |   141.76 |        120.33 |     140.84 |

[Late cancellation](phase376-disk.csv) to cleanup took 26.57 ms median and 41.16 ms p95. Each retry rendered 192,064 frames. Median throughput was 27.88 audio seconds per elapsed second. The test separately checked project state, worker cleanup and PCM. This does not measure physical latency or cancellation at a fixed early percentage.

The [installed Linux driver](../../../scripts/performance/linux-packaged-sustained.py) adds 20 edit cycles across 39 saves per fresh process, checking the same canonical Score and initial phrase timing throughout. The supervisor checks the reserved process group after wrapper exit. All 17 Linux package driver tests passed including shifted timing, altered last save and a surviving helper. They run in the ordinary Ubuntu parity job. Local discovery also passed eight Score comparison tests. Host timings are opt-in.

The [three installed Linux trials](phase376-linux.jsonl) used the same host, 1a0534d9c660 binary and driver setup as [Phase 372](#phase-372-first-edit-latency). Run `python3 -I scripts/performance/linux-packaged-sustained.py /absolute/opt/blue-test/Blue --count 3`. All 60 Add Marker, Undo and Redo cycles and 117 saves passed. Each process returned to Welcome and exited cleanly.

| Trial | Opening title KiB | First marked save KiB | Last marked save KiB | Sampled peak KiB | Five seconds after close KiB |
| ----- | ----------------: | --------------------: | -------------------: | ---------------: | ---------------------------: |
| 1     |            178132 |                227312 |               227332 |           227900 |                       227900 |
| 2     |            178552 |                227304 |               227324 |           227796 |                       227796 |
| 3     |            177108 |                225516 |               225536 |           226076 |                       226076 |

The first Add Marker through Undo took 1.13–1.15 s. Medians over cycles 2–20 were 92.2, 91.5 and 92.6 ms. RSS rose substantially between open and first save, then grew by 20 KiB from first through last marked save in each trial. The process retained the higher footprint at Welcome. This workload exercises repeated branching at a savepoint. It does not establish unbounded history behavior, allocator ownership or absence of leaks.

## Phase 387 Apple silicon CI reliability

On 30 December 2026 the twelve consecutive `codex/rust-gpui` pushes from [12cf0a63d](https://github.com/kunstmusik/blue/actions/runs/52651355512) to [afd20e942](https://github.com/kunstmusik/blue/actions/runs/52704948471) requested 48 first-attempt Mac jobs. Eight pushes experienced runner acquisition failures. The [report](../../../scripts/macos-runners.mjs) read the GitHub attempt jobs and check annotations. With `--first` and the following run IDs it counted 35 successes, three execution failures and ten confirmed zero-step cancellations. The 62,391 seconds of waiting and 33,128 seconds of assigned runner time are sums across overlapping jobs, without controlling cache state or runner load.

```text
52704948471 52703503898 52695594652 52694684689 52677080675 52662381787
52659767202 52655492873 52654963847 52654346301 52653782020 52651355512
```

Without `--first`, the last push reported four initial jobs and three retried jobs across two additional attempts, without recounting carried successes. Total wait was 4,513 seconds and assigned time was 3,345 seconds. Four of ten first-attempt cancellations in the sample affected the separate host MIDI job. Consolidation removes one assignment per ordinary push. Its effect on queue and runner time needs a new sample.

The desktop and MIDI host commands retain their independent workspaces. Local Apple silicon host checks with Rust 1.91.0 passed the no-default feature dependency guard and 13 MIDI tests with two opt-in skips. No equipment was opened. [Rollout and recovery](../../delivery.md#macos-runner-delays) require the listener on the default branch for GitHub event delivery. See [Phase 394](#phase-394-candidate-platform-and-runner-checks) for the hosted consolidation and live watcher retry. Listener delivery remains open.

The combined local sequence passed 26 desktop MIDI tests, the full desktop verification with 3,026 passed and 288 opt-in skips on Rust 1.101.0, then the separate host checks above. The focused validator and runner suites passed 46 tests and the workflow checker passed 128 contracts. Independent review prompted fixes for empty job lists, superseded PRs, changed or ambiguous failures and unintended runner assignments. The reviewer verified all four corrections.

A read-only replay used GitHub attempt data with a simulated write endpoint and no sleeping. It would retry [a single audio acquisition failure](https://github.com/kunstmusik/blue/actions/runs/52677080675/attempts/1) and [the second installer attempt](https://github.com/kunstmusik/blue/actions/runs/52704948471/attempts/2). It left [a mixed test and scheduling failure](https://github.com/kunstmusik/blue/actions/runs/52703503898), the successful third attempt and [an approval request with no jobs](https://github.com/kunstmusik/blue/actions/runs/52636800612) alone. No GitHub write was made during this replay.

## Phase 388 Matched visual acceptance

The [comparison workflow](../../../apps/blue/audit/README.md) produced six paired reports with 24 viewport and state pairs on macOS. The source baseline was ee570a411 plus the capture changes. See [inspected forms and limitations](../desktop-workbench/evidence.md#phase-388-matched-desktop-forms). Reports also generated for scripts, Clips and Csound. Generation alone does not establish visual acceptance. The new shared project fixture digest was `c3722285ed2cd224eafc6685b6547c9b005b706eee09285f7eca5a88a8160a01`.

Review caught unnecessary scrolling of the wide Realtime form and interchangeable same-size screenshots. A fresh run verified the full wide form, capture hashes and the embedded and on-disk Properties fixture. The other studies check image hashes and rely on their own setup for content. All 14 audit tests and visual-audit Clippy passed. No production dependency changes.

## Phase 392 Installed and simulated workload results

Installed Ubuntu 24.04.4, Linux 7.0.0-31, Xvfb and software Vulkan on blue-linux. The Debian package from ee570a411 was installed under a private dpkg root. Every launch verified the executable identity and used a fresh Blue profile with a disposable sine.blue. The [paired driver](../../../scripts/performance/linux-packaged-workload.py) starts five pairs per condition with an empty private Mesa cache then reuses only that cache within the pair. No system cache flush. All observations count. These are title changes and process exit times, with polling and graphics instrumentation included.

Median milliseconds across the two sequences. The [Undo sequence](phase392-paired.jsonl) adds a marker, undoes, redoes and saves. The [Save sequence](phase392-save.jsonl) saves immediately after adding the marker.

| First command after marker | Mesa   | Launch to title | Marker |    Undo |    Save | Close | Quit to exit |
| -------------------------- | ------ | --------------: | -----: | ------: | ------: | ----: | -----------: |
| Undo                       | Empty  |          243.21 |  43.22 | 1081.83 |   51.59 | 58.58 |        36.19 |
| Undo                       | Reused |          210.01 |  41.83 |   50.86 |   52.71 | 60.10 |        37.40 |
| Save                       | Empty  |          254.79 |  43.10 |       — | 1103.05 | 64.19 |        44.21 |
| Save                       | Reused |          211.62 |  72.65 |       — |   53.83 | 61.52 |        37.00 |

The delay follows the command immediately after the first marker with an empty shader cache. It cannot yet be attributed to a particular function. These times cannot establish native GPU latency, first presented frame or independent project load time.

The [three sustained sessions](phase392-sustained.jsonl) ran 20 Marker, Undo, Redo and Save cycles each, including 19 additional saves with markers removed. The driver validated all 117 saves. Sampled process-tree RSS in KiB follows. The peak includes shared pages per process and may miss short-lived allocations.

| Trial |   Open | First marked save | Last marked save |   Peak | Five seconds after close |
| ----- | -----: | ----------------: | ---------------: | -----: | -----------------------: |
| 1     | 189348 |            235748 |           235780 | 236112 |                   236112 |
| 2     | 190144 |            236256 |           236224 | 236580 |                   236580 |
| 3     | 189436 |            236296 |           236316 | 236628 |                   236628 |

RSS changed by at most 32 KiB between the first and last marked saves and stayed high at Welcome. These edits branch across the savepoint each time. They do not establish allocator ownership or bound memory with long linear histories.

On Apple silicon the debug GPUI test executable used the engine and libzmq copied from the candidate DMG. Repeat the Phase 376 protocol with `desktop_exchange_stop_and_replay` and `desktop_exchange_cancel_and_render` serially. Each series has three warmups and twenty measured trials. Median and nearest-rank p95 in milliseconds follow.

| Operation                                            |            Play |          Replay |
| ---------------------------------------------------- | --------------: | --------------: |
| [Preparation indicator clears](phase392-startup.csv) |   11.85 / 17.10 |   12.47 / 18.85 |
| First reported progress                              | 172.48 / 199.58 | 165.81 / 190.62 |
| [Stop to generation lock available](phase392-ok.csv) | 109.57 / 133.94 | 115.74 / 133.63 |

All 46 paced null captures crossed the signal threshold at frame 12,033. That frame is a sample position. Neither preparation nor progress measures completion of compilation or sound at the hardware. All 23 [disk retries](phase392-disk.csv) verified 192,064 frames. Median throughput was 27.38 audio seconds per elapsed second. Cancel to cleanup took 36.80 / 40.40 ms with a finished staged WAV. Cancellation at 5% remains unmeasured.

Run `pnpm rust:ui:test -- --ignored --nocapture --test-threads=1 desktop_dense_score_gestures desktop_composition_edit_` on the same Mac. The [serial debug GPUI run](phase392-edits.txt) excludes steps 1–3 from the median and p95 below. Discarded an overlapping preflight for timing. All three tests verify state outside the intervals. Each ends its timer on the parked event loop. The dense drag includes press, move and release. The other two time release after preview. Values in ms.

| Workload    |            Edit |          Undo |          Redo |
| ----------- | --------------: | ------------: | ------------: |
| Dense Score | 181.13 / 185.66 | 39.90 / 48.09 | 36.28 / 38.01 |
| Piano Roll  |     6.40 / 6.58 |   6.36 / 6.41 |   6.34 / 6.67 |
| Nested BSB  |     1.76 / 1.87 |   1.58 / 1.65 |   1.62 / 1.66 |

Dense pan took 27.90 / 28.44 and selection 106.89 / 112.81. All 2,000 positions were checked after 23 retained edits. The other probes undo to their original state between samples. No elapsed-time gates. Repeat with release binaries and presented frames before inferring user latency.

## Phase 393 Candidate downgrade and recovery

Used Ubuntu 24.04.4 with Xvfb and software Vulkan. Compared 1a0534d9c660 (artifact 18211540031, [pinned digest](#phase-375-installed-linux-rollback)) with ee570a411699. Both Debian control archives contained only control metadata. A separate private dpkg database cycled older → candidate → older. Each step reported the expected package version and recursively matched a separate installation. This used `--root`, `--force-not-root` and `--force-depends` without system writes. It does not establish dependency resolution or privileged installation.

Ran the [package driver](../../../scripts/performance/linux-packaged-rollback.py) separately with the two installed executables and with the older executable and the candidate’s extracted AppRun. Both [observations](phase393-rollback.jsonl) passed. The candidate was killed after both autosaves appeared. Checksum, path, private snapshot and sibling XML agreed. The original project and WAV survived. The earlier executable opened a recovered copy with the same relative media, accepted another marker, undid and quit. Recovery used the verified copy in place of the native picker.

Across three launches the legacy instrument imported once. Downgrade retained six library nodes with the 20,632-byte WAL and 120% zoom. The initial backup restored five nodes at 110%. The database alone missed the latest folder. Layout and folder changes used synthetic inputs. Both backups and legacy sources stayed intact.

On Apple silicon the two Linux driver unit tests and 70 desktop cases passed with one ignored. Four separate engine runs covered publication, cancellation and retry. These include failed-save recovery, competing windows, render cleanup and destination protection at test seams. Forced interruption during actual disk writes, a native recovery picker and whole-system rollback on Windows and macOS remain open. Use isolated accounts and preserved profiles there.

The [cross-client rollback harness](../../../rust/parity/rollback.mjs) also passed separately and in `pnpm rust:libraries:test` with all 22 library integration tests. A backup lacking import_changes passed SQLite integrity checks. Rust refused the staged image. The Electron repository refused startup and restored the damaged destination and its distinct WAL, SHM and journal sentinels. Both retained the selected backup, settings, XML and media by digest. These companions were controlled closed-file inputs. The Linux trial used a committed, uncheckpointed WAL left by a synthetic writer after exit.

## Phase 394 Candidate platform and runner checks

Candidate `ee570a411699804529452039af02ff5645535599` on [Develop 52773690012](https://github.com/kunstmusik/blue/actions/runs/52773690012) finished with 15 successful jobs and the expected reference-workspace skip. The [consolidated GPUI job](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163344655171) on macos-26 restored both desktop caches. It passed 26 targeted MIDI cases, 3,026 ordinary desktop tests (288 ignored), the portable dependency check and 13 host MIDI tests (two ignored).

The live `node scripts/macos-runners.mjs --watch 52773690012` found two confirmed first-attempt acquisition misses and issued one failed-jobs retry. A read-only report after completion counted only two new jobs. All Mac labels are Apple silicon.

| Job                                                                                       | Image    | Attempt | Queue s | Run s | Result    |
| ----------------------------------------------------------------------------------------- | -------- | ------: | ------: | ----: | --------- |
| GPUI                                                                                      | macos-26 |       1 |       3 |   589 | Passed    |
| Installer                                                                                 | macos-26 |       1 |     901 |     0 | No runner |
| Csound                                                                                    | macos-15 |       1 |     902 |     0 | No runner |
| [Installer](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163369374555) | macos-26 |       2 |       3 |   698 | Passed    |
| [Csound](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163369375272)    | macos-15 |       2 |     607 |  1852 | Passed    |

Totals are 2,416 queue and 3,139 runner seconds summed across overlapping jobs. This proves the local watcher worked for this event. Verify `workflow_run` delivery separately after default-branch deployment. All three package jobs restored the installer vcpkg, release dependency, Maven and pnpm caches.

| Artifact                                   |          ID | SHA-256                                                            |
| ------------------------------------------ | ----------: | ------------------------------------------------------------------ |
| blue-macos-arm64-0.1.0-ee570a411699.dmg    | 18253239092 | `8305ae1f40144e67ab97a227a96168db78cd74bfe142cb8beccc9cb4e3457806` |
| blue-windows-x64-0.1.0-ee570a411699.exe    | 18251956334 | `a13a57a0085e9b64e6edac1d1e087c66dc7e6629fda8c9a622cc0f2014d5201a` |
| blue-linux-x64-0.1.0-ee570a411699.deb      | 18250589532 | `05da1f0f85cb667fc971c57a3d76081f2990edc0dfe1f9a0a5496b0a0e903efe` |
| blue-linux-x64-0.1.0-ee570a411699.AppImage | 18249913862 | `fdb1ae432e33cc0e3e26046eda47a1a8724c84eecfcf1f5a6d39b5ef8da29c2a` |

Verified the artifact contents against size, format and digests. The DMG passed image verification. Its arm64 app copy passed deep strict ad hoc signature verification. Notarization is unverified. The Debian payload matched the extracted AppImage recursively. [Installed recovery](#phase-393-candidate-downgrade-and-recovery) used both. The [Windows package](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163344655223) installed under NSIS, passed both Rust host loopback cases with the installed DLL and engine, and found no surviving engine.

The [Windows desktop](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163344655175) passed 2,965 headless cases, including endpoint checks and DLL ordering, the warmed offline launcher and file-backed virtual exFAT publication. The Linux desktop passed 3,016. Both [Windows](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163344655097) and [Linux](https://github.com/kunstmusik/blue/actions/runs/52773690012/job/163344655610) passed eight host MIDI cases. All three Stock Csound jobs passed four historical client ownership cases and both Rust host transport cases. The Mac DMG engine and libzmq also passed two local Rust host loopback integrations and two libzmq component checks.

The Windows host job skipped its opt-in credential and per-launch key rotation case. Confirm that case with the installed DLL on a subsequent push. Exercise the installed desktop with its own process and device lifecycle separately. Require physical audio output, MIDI input and unplug, native keyboard, pointing devices and assistive technology in isolated test environments. A file-backed volume cannot establish physical device removal or reliability.

After the candidate run, the Windows smoke step increased from 13 to 14 required tests and the installer job gained an explicit check using its own DLL after upload and cleanup. Locally 37 validator tests and 130 workflow contracts passed, including rejection of incorrect shell, working directory, missing test names and empty runs. The corresponding two desktop cases and the exact library test passed on Apple silicon.

## Phase 395 Installed candidate reassessment

The [assessment](migration-readiness.md#phase-395-candidate-assessment) is for [ee570a411](#phase-394-candidate-platform-and-runner-checks). The later branch includes visible changes. Repeat package qualification for a new candidate before treating those changes as installed.

At the installed revision, 20 active changes had 39 unchecked tasks including 13 visual comparisons. The reconciled tree has 19 changes, 38 unchecked tasks and twelve visual comparisons. Count only top-level change directories and lines starting with `- [ ]` in their tasks.md, with `Visual —` for the visual subset. One existing change and five new changes qualified for archive. The completed Project Properties comparison covers its own fields. Project Defaults and MIDI Import are useful samples but leave the Score and Blue Live outlines and the 2× Sine ruler comparison open. Those two changes remain active. The count includes new checks for individual title glyphs and hosted Windows evidence.

The [inventory](../../electron-parity.md) still has unresolved cells in 67 of 69 workflows and all 50 matrix rows. The five-step cumulative scenario remains partial. An unresolved row can describe an unobserved platform interaction even when the operation works in a simulated desktop. Resolve each named case on its own evidence.

## Hosted verification of 794ec0057

[Develop 52799706838](https://github.com/kunstmusik/blue/actions/runs/52799706838) tested `794ec0057f1c4c47f1ccf01a29624caec1be3438` and finished with 15 passes and one expected reference-workspace skip. The Apple silicon desktop passed on the first attempt. Both the installer and Stock Csound jobs waited 902 seconds without acquiring a runner. The local `node scripts/macos-runners.mjs --watch 52799706838` retried only those two jobs once. Both passed after queue times of 304 and 329 seconds respectively. Default-branch listener delivery remains untested.

The [Windows desktop](https://github.com/kunstmusik/blue/actions/runs/52799706838/job/163433755078) passed all 14 named checks, including transport selection before endpoint discovery and DLL search order. The full desktop run passed 2,968 tests with 284 ignored. The offline launcher and file-backed virtual exFAT checks passed.

The [Windows installer](https://github.com/kunstmusik/blue/actions/runs/52799706838/job/163433754821) installed the NSIS package. Its engine and DLL passed both Rust host loopback cases and process cleanup. The separate `loopback_tcp_requires_credentials_and_rotates_both_keys_per_launch` run passed one test with none ignored using the installed `0.1.0-794ec0057f1c\libzmq.dll`. The ordinary host suite skips that opt-in test. The downloaded archive passed integrity checks and contained x64 desktop, engine and library binaries.

Verified each download against GitHub’s size and SHA-256.

| Artifact                                   |          ID | SHA-256                                                            |
| ------------------------------------------ | ----------: | ------------------------------------------------------------------ |
| blue-macos-arm64-0.1.0-794ec0057f1c.dmg    | 18265312959 | `c324a66736da80979af60054ec4e8ef2e09808880e883953f7cc550e59fdd9e6` |
| blue-linux-x64-0.1.0-794ec0057f1c.AppImage | 18262677608 | `a4c96db7fe775da170c85aaf8776b8680c25f63214b97b3d4e1a0d45cb437195` |
| blue-windows-x64-0.1.0-794ec0057f1c.exe    | 18262388272 | `49a497321ec4e018d51c7c077a0fa4fc925d1e8c32fc872b6044e2ecd291d82c` |
| blue-linux-x64-0.1.0-794ec0057f1c.deb      | 18262142600 | `fc7383c0b5f23776cdbc6780a6316ee5003976c578f4d53c00bf3284d7801e07` |

The [Debian package and AppImage](https://github.com/kunstmusik/blue/actions/runs/52799706838/job/163433754190) had identical application trees after private installation and extraction. Debian, Fedora and Arch compatibility jobs passed. On blue-linux, the [rollback harness](../../../scripts/performance/linux-packaged-rollback.py) completed recovery from `794ec0057` to `ee570a411` with a disposable profile under Xvfb and software Vulkan. This exercised the Debian payload only.

The [Mac image](https://github.com/kunstmusik/blue/actions/runs/52799706838/job/163456211580) passed image verification, and its arm64 app copy passed strict deep ad hoc signature verification. With the bundled engine and libzmq, four local desktop tests passed for Play, Stop, render cancellation, AIFF and WAV output, plus two host loopback tests. These used test clients and null output. Each of the three hosted Stock Csound jobs also passed four historical client ownership tests and both Rust loopback cases. Notarization, physical audio, MIDI, removable media and interactive driver teardown remain unverified.

## Phase 400 Desktop playback and render cancellation

The [Apple silicon study and raw observations](phase400-audio.md) combine a simulated desktop client with the `ee570a411` packaged engine and libzmq. All 46 paced null passes reached the first verified note at frame 12,033. Median times from Play and replay to the observed buffered signal were 392.851 and 383.856 ms. These include authored silence, file buffering and polling. Session admission bounds compilation from above.

The sixth original 64-frame pilot missed its cancellation window. A separate one-frame control-period study passed 23 cancel and retry pairs, including three warmups. Independent review moved the timing boundary to the request inside `Job::cancel`. Despite the same 5% trigger, progress received by the request ranged from 5% to 63% in measured pairs. Median request to observed worker release was 41.791 ms. The competing file survived, staging cleared and the retry WAV passed PCM checks. Preserve the [remaining measurements](../../changes/measure-desktop-audio-lifecycle/tasks.md), including the original block size, installed UI and physical audio.

## Phase 401 Installed profile downgrade and restore

The [two-package probe](../../../scripts/performance/README-installed-profile-rollback.md) passed on Apple silicon with `ee570a411` and `d9f773064` payloads from verified disk images. The [candidate DMG](https://github.com/kunstmusik/blue/actions/runs/52814826416/job/163485455406) was artifact 18267583214, SHA-256 `c92a933e762ef45fb0217784e8037176a7ce2457175b81a64419e24ca1efb5d2`. Image verification and strict deep ad hoc signature verification passed. The [four launches](phase401-rollback.jsonl) recorded distinct fresh project paths in Recents and opened Libraries with the startup coordinator idle. All four owned processes exited with zero status on SIGTERM.

The older version migrated the legacy profile with six nodes and 110% zoom. The candidate retained six nodes and a seeded 120% setting. A synthetic writer left a seventh node in a 20,632-byte committed WAL. The older app reopened that copy at seven nodes and 120%, then the pre-upgrade backup at six and 110%. Project, media, prior backup and legacy source digests were preserved. This observes stored preferences, repository startup and recovery from a committed journal. Interactive saves, system installation and rendered zoom are separate checks.

Independent review tightened lease observation, required a successful checkpoint on the stopped candidate before the synthetic edit and delayed readiness reads to avoid interfering with Windows file replacement. Twelve focused tests passed. [Native Windows execution](#phase-418-windows-installer-rehearsal) requires a disposable graphical session with two verified payloads. The Windows probe deliberately stops its own process abruptly. A simulated subprocess exit on macOS cannot qualify Windows Quit.

## Phase 403 Render cancellation at smaller blocks

The [two 64-frame series](phase403-audio.md) keep four seconds of audio and the same cancellation trigger. The original workload missed its window in five of twenty measured attempts and failed the opt-in qualification. The more expensive Pulse source caught all twenty. All 46 attempts including warmups preserved the competing destination, cleaned staging and passed verified PCM retry. Six ordinary harness checks passed. These measurements use a debug GPUI client with a packaged engine on Apple silicon. The original workload and independent process-exit timing remain open.

## Package recheck after the prompt fix

Compared ffdabf32c and 0b1ac7816 with disposable projects and profiles. These checks used the original binaries and resources from the [earlier](https://github.com/kunstmusik/blue/actions/runs/52850816347) and [later](https://github.com/kunstmusik/blue/actions/runs/52854217989) installer jobs. The later run exposed a separate [focus test expectation](../desktop-workbench/visual-audit.md#platform-specific-focus-wrap).

- Apple silicon passed [profile rollback](../../../scripts/performance/README-installed-profile-rollback.md) after verifying both disk images and bundle signatures. The application SHA-256 values were 70cee11619e1f36bfe5af1720aded09feee232cbe306dc092aab65aba4e08f75 and 5eca780603f3118dd68539a72a8dcdd84671f4005dec77e0a0543f9db6117667. All four processes exited with status zero on SIGTERM. The older app reopened the newer profile with seven nodes and 120% zoom and the backup with six and 110%.
- Linux x64 passed [crash recovery, migration, downgrade and restore](../../../scripts/performance/linux-packaged-rollback.py) on the [two extracted Debian payloads](../desktop-workbench/evidence.md#phase-405-linux-decision-prompts-and-output). The older app retained six nodes with the committed journal and restored five from backup. Both platforms exercised a 20,632-byte SQLite WAL and checked project and media digests.
- On the second Debian payload, [five batches of twenty zoom restarts](../../../scripts/performance/linux-packaged-zoom.py) and [three runs of twenty edit cycles](../../../scripts/performance/linux-packaged-sustained.py) passed in private Xvfb sessions. Concurrent compilation makes these correctness checks unsuitable as timing baselines. Native display, physical keyboard and Windows profile rollback remain separate.

## Phase 406 Offline render cancellation timing

The [Phase 406 comparison](phase406-audio.md) preserves the initial two missed windows after adding a worker wake. After the Unix reader change, the original, prelocated and stacked series each caught 20 of 20 measured windows. The same monotonic clock records worker retirement and observed desktop cleanup separately. The prior Phase 403 failures remain recorded.

## Cross-platform render cancellation diagnostics

At `46eb95093` plus the [manual Windows driver](../../../scripts/performance/render-cancellation.py), two Apple silicon rehearsals using the Phase 406 packaged engine retained all 115 pairs per run. The original simulated gesture reached the end report on pairs 0, 5 and 8 in the first run and 0, 1 and 8 in the second. Pairs 0 and 1 are warmups. Both runs failed as intended after verifying the retries. The other four series passed in both runs. These additional runs do not supersede the earlier observations.

The workflow is manual and read-only. Use the [test guide](../../../docs/performance-testing.md#ci-policy) to run it. Independent review led to checking threshold and retirement records against each pair and selecting the test executable with the linked host. The parser tests cover incomplete samples, contradictory timestamps, missed windows and filtered tests. No product or packaging changes. Verify hosted outcomes separately from local rehearsals.

## Phase 407 Desktop integration candidate

The [earlier review candidate](https://github.com/kunstmusik/blue/actions/runs/52799706838) passed on attempt 2. After fetching both refs, `22687c9bacf1d1d342a446084864daff70d87522` was 920 commits ahead of develop `d88265794e336344e660acc28a00654d12b55b11` and zero behind. Both the [render fix](https://github.com/kunstmusik/blue/actions/runs/52875398739) and the [diagnostic addition](https://github.com/kunstmusik/blue/actions/runs/52876366587) passed 15 applicable jobs. That includes the three desktop suites and all three stock Csound jobs. Reference workspace checks are deferred to the PR. On the latter push, the watcher retried only the [unassigned Apple silicon installer](https://github.com/kunstmusik/blue/actions/runs/52876366587/job/163694064734) after 902 seconds queued. The [retry](https://github.com/kunstmusik/blue/actions/runs/52876366587/job/163711126207) waited 304 seconds and passed in 660 seconds. Listener delivery still requires default-branch deployment.

Confirmed four nonempty tester artifacts with suffix `22687c9bacf1` on that run. GitHub artifact IDs were 18295892290 (arm64 DMG), 18294261239 (x64 EXE), 18293701042 (x64 AppImage) and 18293247267 (x64 DEB). The [Windows desktop](https://github.com/kunstmusik/blue/actions/runs/52876366587/job/163694064787) passed 14 named checks with none ignored, 2,976 headless tests with 288 ignored and the virtual exFAT test. The [installed Windows engine and client](https://github.com/kunstmusik/blue/actions/runs/52876366587/job/163694064679) passed loopback and DLL credential requirement and key rotation checks. No physical storage or hardware qualification is implied.

### Cancellation follow-up

The [manual Windows run](https://github.com/kunstmusik/blue/actions/runs/52876387449/job/163694138112) failed its timing criterion. The [raw pairs](phase407-cancellation.csv) include three warmups and 20 measurements per series and configuration. Windows Server 2022 caught 17/20 original and 4/20 prelocated measured windows. All 19 misses had an end report by click entry. Measure Windows pipe delivery and scheduling before attributing the cause. On blue-linux the debug harness caught 0/20 original and 20/20 prelocated windows. All 20 original misses crossed the end during simulated dispatch. With only `--config profile.dev.package.blue-gpui.opt-level=2` added to the test build, both passed 20/20. Both Linux runs used the engine from DEB artifact 18292229124 at `46eb95093`. The full release harness lacked the debug control locator, so these results cover simulated pointer input and real offline synthesis only.

Stacked, one-frame and held-publication controls passed in all three configurations. All 345 pairs protected competing bytes, cleaned staging, preserved project XML and clean history, then verified stereo retry PCM. Time columns are microseconds from the series origin except audio positions. In the disk control the trigger means staged output and the hook records observed cancellation. A kill request does not prove synthesis stopped before the final frame. Keep reliable matched-progress timing and installed input checks open.

## Phase 408 Trusted Windows storage checks

The [desktop workflow](../../../.github/workflows/desktop-checks.yml) and [script preflight](../../../scripts/test-windows-exfat.ps1) restrict the virtual disk test to GitHub-hosted Windows pushes to `codex/rust-gpui` and `develop` in `kunstmusik/blue`. The script compares exact case. The 131 workflow checks, 38 verifier tests and 51 governance tests passed locally, including mutations that drop either branch or widen admission. Independent review verified the qualification record and both guards. It identified the branch scope in the [platform guide](platforms.md#phase-348-disposable-windows-automation), now corrected. No privileges, triggers or installer jobs changed. Confirm actual develop execution and the recovery listener after integration.

## Phase 409 Integration handoff

[Develop run 52884304672](https://github.com/kunstmusik/blue/actions/runs/52884304672) qualified the workflow update at `9655c7480750bfde2faaa3620c167c13c68e6cd5`. All 15 applicable jobs passed. The first attempt completed 14 successfully. Only [stock Csound on Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52884304672/job/163737348028) needed watcher recovery after runner acquisition failed. Confirmed tester artifacts for that SHA include arm64 DMG 18297921739, x64 EXE 18297696205, x64 AppImage 18297185557 and x64 DEB 18296549184.

[Windows](https://github.com/kunstmusik/blue/actions/runs/52884304672/job/163720429245) ran the updated PowerShell script on a file-backed virtual exFAT volume and passed the named WAV test. All 14 smoke tests and 2,976 headless tests passed with 288 headless tests ignored. [Installed loopback and credential rotation](https://github.com/kunstmusik/blue/actions/runs/52884304672/job/163720429801) passed. The local reference preflight passed native workspace checks, 173 Node script tests, the fixture conversion suite and workspace lint with warnings.

Use the draft PR for the final head, tested merge revision and artifact links. Record reference workspace outcomes on macOS, Linux and Windows, Chromium correctness and applicable documentation and npm verification separately from branch checks. The virtual disk step must remain skipped on the PR. Keep the [release assessment](migration-readiness.md#phase-395-candidate-assessment) and [post-deployment recovery verification](#default-branch-runner-recovery) open.

### Integration notification correction

The [first draft run](https://github.com/kunstmusik/blue/actions/runs/52893374446) on test merge `e33ef1466` passed all 18 jobs, including three reference workspaces. [Chromium](https://github.com/kunstmusik/blue/actions/runs/52893374402) passed 340 tests with four skipped. [Docs validation](https://github.com/kunstmusik/blue/actions/runs/52893374429) and [npm consumer checks](https://github.com/kunstmusik/blue/actions/runs/52893374401) passed without deployment or publication. The merge tree matched `63fcbcbc1`. The separate [Mac branch job](https://github.com/kunstmusik/blue/actions/runs/52893352407/job/163774513497) missed a state notification after a successful destroy reply. The log does not establish when its state subscription became ready.

The owner test now waits for a matching READY event on a disposable engine and checks one exact terminal sequence after the final destroy. Independent review prompted serial setup outside asynchronous polling and exclusion of previously buffered notifications. On Apple silicon, all 86 cases across the seven Project Audio suites passed with Csound 7 and the local release engine from `9132966a6` (unchanged native engine source). Two temporary probes suppressed the first ready notification and verified recovery, then suppressed the terminal notification and verified failure. Host test types, the main build and lint passed. No production code changed. Use the [draft PR](https://github.com/kunstmusik/blue/pull/825) for the updated head and merge checks.

## Phase 410 — Rust integration on develop

[PR 825](https://github.com/kunstmusik/blue/pull/825) merged as `6d34291a09fe981a0cc9a0e74a1c68e799773731`.
[Develop](https://github.com/kunstmusik/blue/actions/runs/52913186602) passed all 18 jobs,
including disposable Windows exFAT, installed engine checks, stock Csound,
Apple silicon, and Linux compatibility. The four unexpired tester artifacts
were DMG 18308173932, EXE 18308888733, DEB 18309054039 and AppImage
18309656395. [Pages](https://github.com/kunstmusik/blue/actions/runs/52913186607)
and [browser correctness](https://github.com/kunstmusik/blue/actions/runs/52913186558)
also passed. The default branch delivered [the listener event](https://github.com/kunstmusik/blue/actions/runs/52918123126).
The isolated transition tree passed 131 workflow contracts and 49 tests.
Push and PR verification continue on develop after removing the temporary branch rules.

## Phase 411 — Beta package identity

The desktop Cargo version is 3.0.0-beta.8. Identity tests distinguish beta,
tester and historical installation paths. Both NSIS variants compiled.
Both Apple silicon DMGs passed local mounted application probes and signature
verification with existing native and Java staging inputs. These local builds
establish package behavior only. Hosted builds supply candidate evidence.

The license inventory matched 146 portable and 902 GPUI declarations.
Target notices for all three platforms passed verification and tampering checks.
All 16 pinned Quarto assets matched. The [source inventory](../../../apps/blue/packaging/runtime-sources.md)
records runtime provenance. The AppImage source downloads matched their pinned hashes.

## Phase 412 — Tagged beta delivery

A read-only dispatch on develop rehearses package assembly. Publication
requires a matching annotated beta tag and the release environment. A fresh
draft must match the title, notes and complete verified manifest before publication.
The existing npm delivery remains separate. Workflow and packaging tests cover
mismatched or replaced tags, swapped asset identities, altered checksums, wrong-run
downloads and unexpected publisher steps. All 102 release workflow contracts passed.

## Phase 413 — Disposable downgrade and restore

Three runs of `node scripts/performance/beta-rollback.mjs` exercised the
beta.7 serializers and SQLite code from `664ff6f091b22c7e3eb8ad0b9a4c3abefcca52a8`
with workspace dependencies. A project edit with referenced media reopened across
the Rust edit, Undo and Redo and the historical reader. Duplicate names remained
distinct by SQLite identity. The rollback interop check and 12 Python tests passed.
The old reader rejected newer `audioTiming` content. Retain original projects and
a complete profile backup including library journals before testing.

The isolated Apple silicon installed-profile test with tester `306b5e0dd934` and
a locally staged beta yielded zoom and library counts (110, 6), (120, 6), (120, 7)
and restored (110, 6). This exercises WAL recovery and settings with disposable
data. The historical serializer test does not launch the full Electron UI.

## Phase 414 — Candidate qualification tooling

The independent verifier checks six local files, manifest, sizes, hashes and
the expected commit. Public verification additionally checks the published
prerelease, annotated tag and GitHub asset records. Eleven verifier tests
passed on Node 22, including negative cases. The combined release, manifest,
verifier and workflow suite passed 51 tests. The CLI also accepted a complete
synthetic directory. See Phase 416 for candidate-specific results. Audio
devices, MIDI hardware and screen readers require separate checks.

## Phase 415 — Beta tester instructions

The [beta instructions](../../../docs/beta-installation.md), manual, changelog
and release guide distinguish the Rust beta from earlier Electron installers
and document backup, downgrade, known limitations and support. Workspace
tests, lint and 51 governance tests passed. Independent review verified
corrections to the manual, release guide and CI coverage. Pages deployment
and edition pinning are checked separately after publication.

## Default branch runner recovery

The [deployed listener](https://github.com/kunstmusik/blue/actions/runs/52918123126)
matched Develop 52913186602, attempt 1. All four Apple silicon jobs succeeded
with 52 aggregate seconds queued and 5,797 on runners. The [candidate listener](https://github.com/kunstmusik/blue/actions/runs/52929122004)
matched Develop 52918520997, attempt 1. All four succeeded after 12,465 aggregate
seconds queued and 5,527 on runners. Both listeners reported zero acquisition
misses and correctly skipped retry. These runs confirm default-branch delivery
and the no-retry path. Phase 394 records the separate live recovery exercise.

## Phase 416 — Beta.8 publication

On 2026-12-31 the owner-approved [Blue v3.0.0-beta.8 prerelease](https://github.com/kunstmusik/blue/releases/tag/v3.0.0-beta.8)
shipped from `33b2123489f02ed79b786b5047a01e378378b9d6`, annotated tag object
`503ae916663e242eab4151cc8f9745283b1a79e6`. The [Develop run](https://github.com/kunstmusik/blue/actions/runs/52918520997)
passed all 18 jobs, including the three stock Csound lanes, desktop, Windows
launcher, exFAT, reference workspaces and four tester packages. [Chromium](https://github.com/kunstmusik/blue/actions/runs/52918520903)
and [Pages](https://github.com/kunstmusik/blue/actions/runs/52918520933) passed.
An unrelated automated Dependabot update for npm tar failed separately.

The [read-only rehearsal](https://github.com/kunstmusik/blue/actions/runs/52918529595)
passed eight jobs and skipped publication. Independent review checked the six files,
package contents, rollback hashes and archive 18314591645 (SHA-256
`b3d669640ac8edd2d3593e0a2bb565eb50049ac33bc1a64a0ca0c38106f5c3aa`).
The [tag run](https://github.com/kunstmusik/blue/actions/runs/52929196035)
rebuilt all four packages and passed nine jobs. GitHub's release environment
had no separate branch or tag policy. The workflow checked the event, tag
object, commit and version. No environment settings were changed.

All six public downloads were fetched without authentication. The public verifier
matched the tag, commit, prerelease status, metadata, filenames, sizes and hashes.
The installers matched the tagged artifacts. The earlier beta.7 remains available.

| Public file           | SHA-256                                                            |
| --------------------- | ------------------------------------------------------------------ |
| macOS arm64 DMG       | `526f5489968daca31e8a5776f5a4605881c827b37c15c6a1e5aceef1df5014df` |
| Windows x64 EXE       | `d512de3e8d2174709f974143a95da7a2baf90de8cf4faa933a6ed39a8b9ac4b5` |
| Linux x64 DEB         | `a809696f727c5ecdbe47617ea5eb571438221593acb94c9dcfacf7ec8bb595ee` |
| Linux x64 AppImage    | `1e03a83bd12c1eac17fcdc80e66a154e17bab7b4827a91da089313b69b998949` |
| checksums-sha256.txt  | `bb628e1f13c552143a2a4762d04cff492207addaa483fe9053b991fff807a2a8` |
| release-manifest.json | `6482f7061d9f955cd4ee6f45ddbbffb31e307258406238d537713d7cab7a1158` |

Both the rehearsed and public DMGs passed mounted signature verification, all
four installed probes and isolated Apple silicon rollback against tester
`306b5e0dd934`. Zoom and node counts went from 110/6 to 120/6, 120/7
on downgrade and 110/6 after restore with a 20,632-byte WAL. On Linux the
first harness rejected the new beta path before launch. The corrected test
recognizes distinct tester and beta paths and rejects ambiguous AppImage
payloads. Both sets of extracted DEBs and AppImages passed crash, media,
journal, downgrade and restore checks under Xvfb with software Vulkan. The
published packages ran identical Blue binaries (SHA-256
`0f4482d6a1f350b59b2bcd77f6fd3bf04fa9eaaadfcb94acc1eceadaef4d576c`).
The journaled change yielded six nodes and the original backup restored five.
The AppImage also passed on Debian, Fedora and Arch. Both Windows installer
jobs passed installation checks, installed Rust loopback and DLL credential
requirements and rotation. No manual Windows desktop or profile rollback
claim follows. See [remaining qualification](migration-readiness.md#phase-416-beta-decision).

## Phase 417 Windows progress and Linux cancellation

The [baseline](#cancellation-follow-up) records all five series for both hosts. In Windows debug, 3/20 original and 16/20 prelocated measured attempts already showed the end before click entry. Four warmups also missed. The instrument observes progress as the reader parses it. A delayed reader can both coalesce earlier reports and hide a later end. A missed interval is separate from the destination and recovery checks.

The Windows offline stdout reader now checks for data again after requesting a 500 µs sleep on an empty pipe. The former general wait was 5 ms. The shorter sleep increases wakeups on a quiet pipe, can overshoot and cannot be unparked early. The child owner still cancels before joining readers. No new native handles, dependencies or helper processes. Two Windows tests cover EOF, silent inherited writers and buffered cancellation. The [manual workflow](../../../.github/workflows/performance.yml) measures the change separately from installer checks.

On blue-linux, repeated the [Phase 406 protocol](phase406-audio.md) with desktop source `571b3bd03`, Rust 1.101.0 and the same packaged engine as Phase 407 (SHA-256 `da2576ca868878b5481e4923ad772054ac46273c768c6968ead1e81a674ef516`). The Windows wait does not run on Linux. [Raw pairs](phase417-cancellation.csv) use the Phase 407 units and schema. The debug run failed the original timing criterion. All three warmups and 19/20 measured original attempts crossed the reported end during simulated dispatch. No end was observed by click entry. Median time from helper entry to request across all 20 was 10.56 ms, versus 0.138 ms with the pointer prelocated. The other four series passed. All 115 pairs preserved competing bytes, cleaned staging and verified project state and retry PCM. This is a test-client measurement with real offline synthesis. Physical click timing and exact synthesis retirement remain open.

The follow-up added only `--config profile.dev.package.blue-gpui.opt-level=2` to the Linux test build. It caught 18/20 measured original windows and all three warmups. Pairs 11 and 12 reached the reported end during simulated dispatch, so the timing test failed. Median helper entry to request fell to 7.92 ms versus 0.118 ms with the pointer prelocated. The other four series passed. All 115 optimized pairs protected competing bytes and passed cleanup and retry checks. Across both builds the [230 records](phase417-cancellation.csv) include every warmup and failure. Unlike Phase 407, optimization did not eliminate all misses. This result does not exercise the Windows reader or a release UI.

On Apple silicon the focused offline suite passed 23 tests with two opt-ins ignored. The first full run reported a catalog mismatch from untracked local examples. Repeating the same three changed Rust files against a clean checkout passed 3,041 tests with 295 ignored. Independent review checked shutdown and the recorded samples. The held-publication rows now put helper entry in the click column and leave the unobserved request blank. Both Python validator tests and OpenSpec validation passed. See the hosted results below.

### Phase 417 hosted Windows results

On `f0a48a4cf` the [Windows desktop job](https://github.com/kunstmusik/blue/actions/runs/53016171761/job/164157797868) passed 2,980 tests, including both new reader tests, with 288 ignored. The [Windows timing run](https://github.com/kunstmusik/blue/actions/runs/53016193475/job/164157873913) **failed the original 64-frame series**. Its three warmups and 20 measured attempts all crossed the reported end between entering the test click helper and submitting the request. Unlike the earlier Windows study, no attempt had already reported the end at helper entry. The prelocated series caught all three warmups and all 20 measured windows, up from 4/20 measured previously. These are different hosted runs and cannot isolate scheduler effects.

Across all 20 measurements per series, median helper-entry to request was 15.224 ms in the original series and 0.176 ms prelocated. The [ordinary helper](../../../apps/blue/src/workbench/docking_test.rs) drains the simulated executor before locating the button. The [prelocated control](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs) also delivers both events before draining. This comparison changes both lookup and event delivery. It cannot attribute the gap to either one individually. The stacked, one-frame and held-publication series passed. All 115 Windows attempts completed the file, cleanup and retry audio checks. The [345 combined records](phase417-cancellation.csv) retain all Linux and Windows misses.

The reader contract covers progress and shutdown. The [matched-progress study](../../changes/measure-desktop-audio-lifecycle/tasks.md) remains open. Next isolate time spent draining the test executor before and between input events. Preserve the original workload and all failure criteria. A simulated click is insufficient to establish installed desktop latency.

## Phase 418 Windows installer rehearsal

The [manual Windows workflow](../../../.github/workflows/windows-rollback.yml) pairs the public beta.8 installer with a later, verified Develop tester EXE. The selector matched artifact 18338611940 from [571b3bd03](https://github.com/kunstmusik/blue/actions/runs/52984770920) and verified ancestry. The Windows job passed. The overall run failed after three attempts to acquire an Apple silicon installer runner. The [runbook](../../../scripts/performance/README-installed-profile-rollback.md#disposable-windows-installer-rehearsal) records the four launches, profile isolation, prior-version checks and abrupt termination boundary.

Sixteen Python rollback tests passed on Apple silicon. Independent review led to separate job and run conclusions in the log along with the previous revision. The workflow checks package digests before either install. No system upgrade or user profile change was attempted.

The [hosted Windows rehearsal](https://github.com/kunstmusik/blue/actions/runs/53018281874/job/164164820468) passed on x64 with the public beta.8 installer at `33b212348` and the [Develop installer](https://github.com/kunstmusik/blue/actions/runs/53016171761/job/164157797663) at `f0a48a4cf` (artifact 18351357257, SHA-256 `f27b8570a2c0a75195a86140bb9e87f892a0a543459d3df90de0764556c4fbdd`). The installer job had succeeded while other jobs were still running. Both installs passed payload verification. The previous, candidate, downgrade and independent restore launches reported zoom settings of 110%, 120%, 120% and 110% and library node counts of 6, 6, 7 and 6. Downgrade recovered the committed journal entry. The backup restored the original state. Project, source media and legacy checks passed. All four processes were deliberately terminated after readiness. This does not qualify graceful Quit, an in-place system upgrade or a real user's profile.

## Phase 422 Installed beta workload

On blue-linux (Ubuntu 24.04.4, kernel 7.0.0-31, Xvfb and software Vulkan), a private extraction of the published beta.8 Debian package supplied Blue, SHA-256 `0f4482d6a1f350b59b2bcd77f6fd3bf04fa9eaaadfcb94acc1eceadaef4d576c`. The [protocol](../../changes/measure-desktop-composition-workloads/design.md#phase-422-published-beta-baseline) uses a fresh profile and disposable sine.blue for every launch. All 23 launches completed. No system cache flush, discarded warmups or timing thresholds. Thirty local Python driver tests passed.

The [Undo sequence](phase422-undo.jsonl) adds a marker, undoes, redoes and saves. The [Save sequence](phase422-save.jsonl) saves immediately after adding the marker. Five pairs per sequence reuse only the private Mesa cache, with 28 shader files after each run. Times are median milliseconds from launch or shortcut to title observation, or Quit to exit. The combined interval starts at the marker shortcut and ends at the title change for the next command. It includes the time to dispatch that second shortcut.

| Sequence | Mesa   |   Open | Marker |   Undo |    Save | Close |  Exit | Marker through next command (median and range) |
| -------- | ------ | -----: | -----: | -----: | ------: | ----: | ----: | ---------------------------------------------: |
| Undo     | Empty  | 250.99 | 794.77 | 337.51 |   50.98 | 57.92 | 45.01 |                            1138.37 (1128–1362) |
| Undo     | Reused | 223.25 |  49.49 |  48.45 |   53.16 | 58.03 | 36.12 |                                102.25 (91–130) |
| Save     | Empty  | 252.63 |  54.54 |      — | 1115.91 | 56.90 | 44.29 |                            1167.80 (1160–1188) |
| Save     | Reused | 221.57 |  42.27 |      — |   51.59 | 61.23 | 44.14 |                                 95.26 (94–133) |

The delay can fall on either side of the first observed dirty title. Comparing the combined interval avoids attributing it to Save or Undo alone. As in [Phase 392](#phase-392-installed-and-simulated-workload-results), cache reuse coincides with a much shorter interval. Title polling, software rendering and the fixed empty-first order limit causal interpretation. Native frame presentation and input latency remain open.

The [three sustained sessions](phase422-sustained.jsonl) each verified 20 marked saves and 19 intervening empty saves. First marker through Undo took 1129, 1277 and 1128 ms. Medians over cycles 2–20 were 93, 92 and 92 ms. Process-tree RSS at open was 176988, 176988 and 176732 KiB respectively. From the first to the twentieth marked save each rose by 20 KiB. The peak samples were 226788, 227032 and 225652 KiB, also the values five seconds after closing the project. This measures retention in a still-running process with repeated edits across savepoints. It cannot establish leak freedom, deep history costs or audio performance.

## Phase 423 Manual and CI review

Updated [11 manual chapters](../../../docs/manual/README.md) and the [tester guide](../../../docs/beta-installation.md) against Rust desktop controls. The manual distinguishes the published beta.8 About screen from later builds. Quarto 1.11.10 rendered 37 pages with an isolated cache. The local reference and anchor check resolved 2,797 links and the rendered GFDL copy matched the source. Independent review clarified when to restart Blue Live Repeat and how to match a running MCP endpoint after a port change. Older screenshots and some chapters still describe Electron. The [Pages workflow](https://github.com/kunstmusik/blue/actions/runs/53016171687) redeployed and verified the registered editions. Their pinned source revisions did not change.

For [Develop on 571b3bd03](https://github.com/kunstmusik/blue/actions/runs/52984770920), `node scripts/macos-runners.mjs 52984770920` confirmed that Csound on macos-15 and GPUI and the reference on macos-26 passed on the first attempt. The macos-26 installer queued for 902, 902 and 901 seconds, with zero runner seconds and no steps across the initial attempt and both retries. There is no DMG from this run. The retries requested only the failed job. This is a runner acquisition failure even when no other Mac job in that attempt is running. Keep Apple silicon and the bounded recovery policy. Check the next Develop installer before considering a label change.

The [stabilization review](migration-readiness.md#phase-423-stabilization-review) separates the published beta from these local changes. The [inventory](../../electron-parity.md) still has at least one partial dimension in 67 of 69 workflows and all 50 matrix rows. This includes qualification gaps. The count does not measure missing features.

For [Develop on f0a48a4cf](https://github.com/kunstmusik/blue/actions/runs/53016171761), all four tester artifacts were available. Their recorded IDs and SHA-256 digests matched the upload logs for [macOS arm64 DMG](https://github.com/kunstmusik/blue/actions/runs/53016171761/job/164157797667), [Windows x64 EXE](https://github.com/kunstmusik/blue/actions/runs/53016171761/job/164157797663) and [Linux x64 AppImage and DEB](https://github.com/kunstmusik/blue/actions/runs/53016171761/job/164157797585). All three installer jobs reused their native archive and release dependency caches. Debian, Fedora and Arch checks passed. The first Mac GPUI attempt waited 902 seconds without a runner. The Mac installer acquired one after 605 seconds.

Apple silicon verification included the full portable suite, desktop verification, the 40 offline renders, governance and the reference workspace. The isolated checkout needed the normal workspace build and removal of a stale bootstrap directory from the test inventory after an interrupted setup. Workspace lint and tests passed at the exact pushed revision. The working checkout has additional local example and configuration files outside this change.

## Phase 424 Simulated Cancel dispatch

Use the [opt-in cancellation driver](../../../scripts/performance/render-cancellation.py) with the GPUI test client and separate offline engine. Retain the five [original studies](phase406-audio.md). On the same 64-frame Exchange project, locate the rendered Cancel button after the first progress report of at least 200,000 audio microseconds and exclusive creation of the competing destination. Vary the waits for the test executor to become idle before lookup and between press and release. Keep the two post-release waits. Use three warmups and twenty measured trials per series in driver order. Include every miss in the denominator. A reported end by request or known reap before the applicable boundary still fails the study. All safety assertions, saved XML, history and stereo PCM checks still apply. No visible change or dependency, permission or distribution change. Original GPL-3.0-or-later verification.

In the [four separate-update controls](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle/dispatch.rs), each button event runs inside a separate GPUI window update. They dispatch the same event fields as GPUI 0.3.0 directly to the rendered window, bypassing the test platform callback wrapper. Compare the waits within these controls. The unmodified original uses the platform test callback. Neither the original nor these controls move the pointer in advance.

The initial Apple silicon measurements put most of the time inside the mouse-down update. Compare the control that omits both waits with the additional single-update gesture. Both look up the button at trigger time. The latter delivers press and release before returning from the update, so its press interval ends inside the update. The release interval includes the cost of completing that update. A deterministic test for each path requires the real button to request cancellation on release. Keep this immediate gesture confined to a prepared, already rendered Cancel button. It does not model human dwell, hardware latency or a general replacement for synchronization in other UI tests.

### Apple silicon dispatch results

[Raw attempts](phase424-cancellation.csv) on macOS 27.0.1, Rust 1.101.0, debug desktop at `fae79944b` plus these test changes. Engine from the beta.8 Apple silicon package (SHA-256 `c0f283833d0ced9d4966e0deacd50fa6be8b19b18f3f75b9c3bcacf0b91d8887`) with Csound library `300ab1076932b5810d26a146f49f9b7a8ea361ae20e8ecf654d855c100f7f45c`. The initial nine series (207 attempts) preceded the single-update addition. The final ten series (230 attempts) include it. Both runs passed every timing and integrity check. Host load and OS caches were uncontrolled.

Final measured medians in microseconds, twenty pairs each. Request p95 uses nearest rank. Audio progress is the highest parsed report through the request in seconds. The held-publication control records helper entry and hook observation without a request timestamp.

| Delivery        | Entry to request | Request p95 | Entry to helper return | Reported audio |
| --------------- | ---------------: | ----------: | ---------------------: | -------------: |
| Original helper |             3902 |        4192 |                 7456.5 |           2.60 |
| Both waits      |             3924 |        4234 |                 7558.5 |           2.56 |
| Neither wait    |             3991 |        4298 |                 7637.5 |           2.64 |
| Single update   |               66 |          98 |                 4075.5 |           0.26 |

With both waits, the intervals before lookup, in lookup, in the mouse-down update and between events took 8, 5, 3877.5 and 6 µs respectively. The single-wait medians from entry to request were 4029 µs (before) and 3869.5 µs (between). In the single update the measured press took 36.5 µs and the request arrived before finishing the update. The helper still took about 4 ms overall. Use this path for time-critical simulated cancellation. Keep the original helper and all its failure criteria as a control. These timings do not establish which rendering operation dominates the update, when synthesis stopped or how quickly the installed app responds to a physical click.

Local verification passed all 3,047 ordinary desktop tests with 300 opt-in tests ignored, Clippy, the linked debug build and the zoom probe in a disposable checkout. The macOS linker warned about compact unwind table size. The three driver tests, governance, OpenSpec and parity checks passed. Independent review matched all 437 timing rows to their logs.

### Linux and Windows dispatch results

[All 460 attempts](phase424-platforms.csv) used debug desktops at `0b367410d`, Rust 1.101.0 and the ten-series procedure above. Linux used blue-linux and the [Phase 417 engine](#phase-417-windows-progress-and-linux-cancellation) with Csound SHA-256 `9e3e4d702ff03e447f666ef6c61158dccb62bca0472b0933514073c1097e67ee`. The [Windows Server 2022 job](https://github.com/kunstmusik/blue/actions/runs/53030731229/job/164206224794) built engine SHA-256 `f1373fcaeb1fde95064309fe29e7d552b6ca8bdcacc18e147f658531c33383f4` and used Csound `83128e2d1a1d42d4b0643553daee5709e2ba55145b9f522e8609660faefe96e4`. The CSV uses the Apple silicon schema. Wall timestamps are microseconds from the trial clock origin and audio positions are parsed progress in audio microseconds. Blank values indicate unavailable observations.

Both diagnostics **failed the original series and all four separate-update controls**. Every missed window reached the reported audio end during dispatch. None had reached it when the helper started. Counts include 111 Linux and 115 Windows misses across warmups and measurements. The Linux before-only and between-only controls each missed 19/20 measured attempts and 2/3 warmups. The other failing series missed all 23 attempts. The single-update, prelocated, stacked, one-frame and held-publication series passed on both hosts. All 460 attempts verified competing bytes, cleanup, project state and stereo retry audio.

Times below are microseconds across 20 measured attempts per row, including misses. Request and helper return start at helper entry. Cleanup starts at the request. All columns except p95 and misses are medians.

| Host    | Delivery      | Request | Request p95 | Helper return | Cleanup | Misses |
| ------- | ------------- | ------: | ----------: | ------------: | ------: | -----: |
| Linux   | Original      | 10438.5 |       15920 |         20467 |   51160 |     20 |
| Linux   | Neither wait  |   10452 |       11624 |         20565 |   51133 |     20 |
| Linux   | Single update |   149.5 |         161 |         10385 |   51450 |      0 |
| Windows | Original      | 10013.5 |       13135 |       18552.5 |   42499 |     20 |
| Windows | Neither wait  |   10055 |       13778 |         18575 |   42970 |     20 |
| Windows | Single update |     202 |         270 |         12050 |   46362 |      0 |

With neither wait the mouse-down update took 10375 µs on Linux and 9977.5 µs on Windows. Live lookup took 10 and 12 µs. In one update, median audio progress through request was 0.24 and 0.28 seconds respectively. The request now precedes most of the simulated UI work. In the single-update series the median interval from request to child reap was 1.65 ms on Linux and 3.56 ms on Windows. From the same request to observed desktop cleanup the medians were 51.45 and 46.36 ms respectively. No production input or engine behavior changed. The controls remain diagnostic failures, separate from the [ordinary Windows desktop suite](https://github.com/kunstmusik/blue/actions/runs/53030707879/job/164206139609).

### Retry throughput validation

The [driver](../../../scripts/performance/render-cancellation.py) checks each retry rate in a passing series against the verified 48 kHz frame count and retry-to-publication interval. The relative tolerance of `1e-12` permits floating-point rounding. It sets no performance threshold. All 184 [Phase 406 observations](phase406-cancellation.csv) with retained rates agreed when recomputed from their publication and retry timestamps. This arithmetic check does not reclassify cancellation misses.

The [five deterministic tests](../../../scripts/performance/test_render_cancellation.py) exercise the ten series without an engine. Eighteen malformed or inconsistent disk and progress observations passed the old validator and now fail it. Zero elapsed time is rejected before division. The Ubuntu parity job runs these tests separately from opt-in measurements. Local verification passed all 39 workflow contract tests and 51 governance tests. This adds original verification code with the existing Python standard library and no distribution changes. Device measurements and matched-progress comparisons remain open.

## Phase 425 Installed first edit

Use the [first-edit driver](../../../scripts/performance/linux-packaged-first-edit.py) on the [Phase 422 package and fixture](#phase-422-installed-beta-workload). This original GPL-3.0-or-later diagnostic reuses existing tools. It changes no app, dependencies, permissions or distribution. Keep timing opt-in. Run separately from compilation and other performance work.

On the Ubuntu test host (Intel N100), the account lacks access to the GPU render node. Use software Vulkan and private Xvfb at 1200×900 and 100% zoom. Visual inspection confirmed the populated Sine Phrase. Before timing, the clean Score and Undo yielded CRC32 2915074429 and zero marker pixels. Ctrl+M and Redo yielded 2413311760 and 44 pixels. Require both values together on two consecutive samples and the expected title on the current poll before advancing. Retain the first title timestamp, first successful pair (`_first`, `_confirmed`) and joint check (`_ready`) separately. These are sampled observations with polling and command costs.

Run four blocks of five fresh profiles. Each starts with an immediate prime. A and B start with empty private Mesa caches. C and D each receive a separate verified copy of that block's prime cache. A and C send Ctrl+M after finding and focusing the project window. B and D also wait for the populated Score. Use orders ABDC, BCAD, CDBA and DACB. Each condition occurs once per position and follows each other condition once within blocks. Keep primes separate and include failures. Compare median time to the first marked frame from launch and from the key command. Verify Undo, Redo, saved XML including phrase timing, running binary identity, Close, five seconds at Welcome and Quit. These observations cannot establish OS cache state, shader cache hits, native GPU performance or display latency.

### Installed Linux measurements

[All 20 launches](phase425-first-edit.jsonl) completed on blue-linux with driver `0b367410d` and the published beta.8 Debian binary. All 38 driver tests passed locally and on the host. The four primes used fresh private caches. Every measured prewarmed cache matched that block's prime by content and counts. All launches finished with 28 shader files. Every sample passed the frame, title, binary and save checks. The machine's power policy, background processes and system caches were uncontrolled.

Median milliseconds over four launches per row, excluding primes. Open, clean Score and launch to marker start at process launch. Dirty title, marker, Undo, Redo and Save start at the corresponding shortcut command. Open and Save end at title observation. Frame times end at the first sample of the first confirmed pair. Immediate input does not require a clean Score sample.

| Cache     | Input       | Open | Clean Score | Dirty title | Marker | Launch to marker | Undo | Redo | Save |
| --------- | ----------- | ---: | ----------: | ----------: | -----: | ---------------: | ---: | ---: | ---: |
| Empty     | Immediate   |  246 |           — |          43 |   1153 |             1407 |   71 |   67 |   54 |
| Empty     | After Score |  253 |        1083 |          45 |    383 |             1508 |   72 |   53 |   54 |
| Prewarmed | Immediate   |  228 |           — |          67 |    104 |              337 |   70 |   52 |   53 |
| Prewarmed | After Score |  220 |         281 |          51 |     72 |              383 |   73 |   56 |   54 |

With an empty cache, immediate input reached the first marked frame in 1148–1164 ms despite a dirty title in 42–816 ms. Waiting for the populated Score moved much of the delay ahead of the shortcut and increased median launch-to-marker time in both cache conditions. The second prewarmed block was the one exception across the eight within-block comparisons, with a 2.3 ms advantage for waiting. Even after the Score appeared, the first edit took 380–396 ms with an empty cache versus 69–78 ms prewarmed. Undo, Redo and Save were similar across conditions once the marked frame was confirmed. This helps explain the [earlier delay around Save or Undo](#phase-422-installed-beta-workload).

From the last CPU sample before the immediate shortcut to the first marked sample, median Blue process CPU time was 1170 ms empty and 130 ms prewarmed. Main-thread medians were 45 ms in both conditions (10 ms tick resolution). Most additional CPU time accrued outside the main thread. Identifying specific workers requires a trace. Median sampled process-tree RSS at open, peak and five seconds after Close was 182.5, 228.6 and 228.6 MiB with empty caches versus 169.8, 210.7 and 210.7 MiB prewarmed (eight launches each). Shared pages can be counted multiple times. Welcome was still running at the retention sample.

Keep immediate commands available. A fixed startup wait would move the cost and delay useful input. Repeat with an isolated native GPU and display, measuring presentation and graphics work before considering changes to Blue's renderer.
