# Host and editing evidence

These results record the Phase 5 baseline before promotion of the desktop app. The [editing contract](../project-editing/spec.md) and [workbench contract](../desktop-workbench/spec.md) define the current scope.

## Implemented scope

| Consumer                                                                 | Supported operations                                                                                                                                                  | Limits                                                                                               |
| ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| [Portable Rust](../../../rust/crates/blue-data/src/project/host.rs)      | Typed script and resource requests through `ProjectDocument::compile_with_host` for realtime and disk snapshots                                                       | No runtime, filesystem lookup or playback in the model. Unsupported active sources return errors     |
| [Native host](../../../rust/crates/blue-host/src/lib.rs)                 | Explicit JavaScript execution and separate rooted WAV lookup, with a [CLI](../../../rust/README.md#optional-hosts-and-editing)                                        | PCM and IEEE float WAV. No shell, Java service, network or bundled browser runtime                   |
| [Private JS consumer](../../../rust/js/README.md)                        | Initialized Node and web bindings, detached view, typed title and first GenericScore patch, inverse, save, compile, abort and close                                   | No mutable TypeScript object graph. Host supplies resource policy and interpreter                    |
| [GPUI](../../../apps/blue-gpui/README.md#preview-and-edit-blue-projects) | Read-only preview by default. Explicit edit mode, draft controls, history, atomic save, generation diagnostics and Blue Engine playback of a valid committed snapshot | No automatic script execution or audio file access by the compiler. No production editor replacement |

### Execution and resource lifetime

Loading XML never runs code. One invocation owns the runtime until the result is complete or an error occurs. On-load traversal visits the score before Blue Live, followed by participating score objects and then instruments. Script requests carry the language, phase, code, duration and optional external command. The standard hosts accept only JavaScript. Python, Clojure and external requests are extension points verified with callbacks. The native adapter sets a 64 MiB interpreter memory limit and at most 15 seconds per evaluation, with cancellation checked before publication. The supplied [JS adapter example](../../../rust/parity/quickjs-host.mjs) applies equivalent budgets. Treat project code, generated CSD and permitted resources as trusted inputs.

The WASM step API replays pure compilation from earlier responses until the next request. A session resolves each request once. The step API caps the sequence at 256 replies and 8 MiB of serialized replies. Replay costs grow with the number of requests. Consider a resumable compiler before adopting this path for script-heavy projects.

A JS document owns one active operation. Replacement attempts, successful edits, superseding calls, abort and close invalidate it. Ignore late results. Dispose late sessions without using a closed document. Release an acquired session once even on failure. A signal can reject delivery while a noncooperative host finishes cleanup. Synchronous WASM and QuickJS work still occupy their thread. The [lifecycle tests](../../../rust/js/index.test.mjs) cover these transitions, including failed load recovery and real binding limits.

An audio callback supplies the resolved path, channel count, sample rate and frames. The native adapter resolves paths under the configured root, reads WAV headers and rejects unsupported formats. Embedded strings use forward slashes and escaped quotes. Phase 5 covers AudioFile objects and a limited track case with one or two source channels, stereo output, no active mixer, processing, fades, excerpts or loops. The AudioFile comparison covers a stereo WAV and a render offset. The track case has focused Rust coverage only. Preserve the existing TypeScript path for broader track workflows.

### Edit and save lifetime

Each editable GPUI window owns [ProjectHistory](../../../apps/blue-gpui/src/history.rs), one document, inverse patches, semantic labels, a stable savepoint and the last file contents. Drafts are transient. An applied edit, undo or redo stops playback, invalidates old generated text and rebuilds from the canonical document. Failed generation disables playback. Discard affects only the draft. Undo, redo and savepoint branching preserve parameter identities. No-op edits keep the current snapshot.

Save applies any draft and stages canonical XML in the source directory. It preserves permissions, syncs the staged file, checks the current file against the loaded bytes and atomically replaces it on success. Failure retains the dirty history. The check catches observed competing writes and does not lock out other processes between comparison and replacement. The window coalesces close prompts and compares both the revision and current draft before honoring a discard. The [window tests](../../../apps/blue-gpui/src/docking_test.rs) exercise competing operations, stale prompts and playback invalidation.

### Verification

- [Full portable run](verify.json) with all Phase 4 comparisons, plus the selected MIDI replay, Rust host tests, JS lifecycle tests, declarations and [host comparisons](../../../rust/parity/host.mjs). The final warm median was 8.769 seconds, with three measured runs after one warmup. See [Phase 4.5](../rust-development/evidence.md) for machine details and the like-for-like baseline.
- The [shared JavaScript example](../../../rust/parity/scripted.blue) increments one variable during on-load and score generation. The score selects 440 Hz and the instrument uses the same counter. Without on-load it selects 220 Hz. Each version plus the WAV fixture produced byte-identical realtime and disk CSD on native Rust, Node WASM and Chromium WASM against TypeScript. Guest errors, disabled execution and interruption also have coverage.
- The opt-in [offline engine comparison](../../../rust/parity/audio.mjs) checks five projects on TypeScript, native Rust and Node WASM. All 15 disk renders agreed sample for sample, including 88,200 stereo frames of non-silent scripted audio. GPUI tests ran 19 cases with two explicitly audible tests left opt-in. The menu, default audio device and live performance timing were outside this run.

## JS boundary measurements

[Raw observations](consumer.json) from optimized bindings on the same Apple M3 Pro, Node 26.13.1 and Chromium 153.0.8010.12. Reproduce with `pnpm rust:measure-js` after `pnpm rust:verify`. The [measurement loop](../../../rust/js/measure-exercise.mjs) validates note counts, successful loads, repeatable XML and CSD, and round-trip bytes outside the timed calls. Three warmups and 20 trials per row. Times are medians in milliseconds except the nearest-rank compile p95. Copy is one UTF-8 round trip of canonical XML from a batch of 100. Each open/load/close value is a per-document time from 20 cycles.

| Host     | Notes |  Load |  Save | Compile | Compile p95 |  Copy | Open/load/close | Peak WASM MiB | Peak JS heap MiB |
| -------- | ----: | ----: | ----: | ------: | ----------: | ----: | --------------: | ------------: | ---------------: |
| Node     |     1 | 0.028 | 0.035 |   0.009 |       0.030 | 0.012 |           0.029 |          1.38 |            10.17 |
| Node     |   500 | 0.067 | 0.065 |   0.261 |       0.318 | 0.026 |           0.068 |          1.44 |            10.72 |
| Node     | 8,000 | 0.734 | 0.660 |   3.915 |       3.951 | 0.257 |           0.735 |          3.50 |            32.55 |
| Chromium |     1 | 0.033 | 0.035 |   0.010 |       0.015 | 0.014 |           0.027 |          1.38 |             2.39 |
| Chromium |   500 | 0.065 | 0.070 |   0.260 |       0.315 | 0.030 |           0.066 |          1.44 |             4.39 |
| Chromium | 8,000 | 0.600 | 0.680 |   3.895 |       3.935 | 0.303 |           0.602 |          3.50 |            18.61 |

The largest input was 200,268 bytes. Memory peaks are samples between calls. WASM capacity includes reusable pages. JS heap can include transient data and unrelated allocations. The two readings overlap. These observations do not establish leak freedom. The simple scores leave room for interactive use on this machine. Defer a mandatory worker for this trial. Run long scripts and heavy host operations off the UI thread before making them part of a browser editing loop. Repeat measurements with complex real projects before changing defaults.

## Provenance

No new XML form or migration. Preserve the [Phase 2 evidence](../project-xml/evidence.md). Java Blue `3ca3f4057` supplied behavioral references including `blue-core/src/main/java/blue/soundObject/AudioFile.java` and `JavaScriptObject.java`. The TypeScript [runtime ordering](../../../packages/blue-data/src/blue-data/runtime-policy.ts), [JavaScript session](../../../packages/blue-data/src/javascript-runtime.ts) and CSD generation at `d88265794` supply behavior and differential expectations. Retain the [MIT notice](../../../rust/LICENSE-blue-data-MIT). The scripted example adapts Blue's [GPL sine fixture](../../../skills/blue-projects/assets/example.blue) for the test host only.

The new native dependencies are compatible with the existing GPL-3.0-or-later scope. The [inventory and license texts](../../../rust/README.md#provenance) cover rquickjs 0.15.0, core and sys, the bundled QuickJS-NG and foldhash. The [Cargo lock](../../../rust/Cargo.lock) pins allocator-api2, cc, equivalent, find-msvc-tools, hashbrown, relative-path and shlex, all MIT or Apache-2.0. The browser and Node tests use the existing [quickjs-emscripten 0.32.0](https://www.npmjs.com/package/quickjs-emscripten/v/0.32.0), MIT, copyright 2019–2024 Jake Teton-Landis. The private wrapper ships no interpreter. GPUI reuses its existing tempfile dependency. Recheck licenses, notices and corresponding source before distribution.

## Consumer decision

Keep optional execution explicit and preserve the original XML when using a different application. Review the supported project and resource matrix, known limitations, consumer tests, licensing and fallback before switching any shipping defaults. Fall back by reopening an original file in Electron. Never transfer a partially converted document.
