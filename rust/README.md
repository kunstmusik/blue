# Blue project data in Rust and WebAssembly

The [blue-data](crates/blue-data/src/lib.rs) crate implements [musical time](../openspec/specs/musical-time/spec.md), [project XML](../openspec/specs/project-xml/spec.md) and [CSD generation](../openspec/specs/csd-generation/spec.md). [blue-data-wasm](crates/blue-data-wasm/src/lib.rs) exposes the same Rust code to Node and browsers. The [GPUI desktop app](../apps/blue/README.md) links the native crate and plays realtime CSD through Blue Engine. The Rust desktop is the main app. The retired Electron beta and its TypeScript libraries remain the live comparison targets.

For a new development session read the [Rust instructions](AGENTS.md), [ownership map](../docs/modularization.md#rust-and-gpui-ownership) and [delivery checklist](../openspec/delivery.md).

## Run from the repository root

For the main app alone, run `cargo run --locked` from [apps/blue](../apps/blue/README.md#run). To stay at the repository root, give rustup the [desktop toolchain](../apps/blue/rust-toolchain.toml) explicitly. Cargo selects a toolchain from the working directory before reading the manifest.

```sh
cargo +1.101.0 run --locked --manifest-path apps/blue/Cargo.toml
```

The portable and desktop builds intentionally use independent lockfiles, profiles and toolchains. The root `package.json` coordinates comparisons, packaging, governance and the historical Electron workspace. Keep these tools available when testing compatibility.

For native builds without Node, try the [offline launcher](#offline-native-launcher). For full verification use the [pinned Rust toolchain](#standalone-builds), Node 22.20+ or 24.11+ and the repository's pinned pnpm. For a fresh checkout, install the dependencies used by the reference build and Playwright. The setup command installs the WASM target and the matching CLI under `rust/target/tools`.

```sh
pnpm --filter blue-workspace --filter @blue/data --filter @blue/engine-client --filter @blue/app --filter blue-cli install --frozen-lockfile --ignore-scripts
pnpm exec playwright install chromium --only-shell
pnpm rust:setup
```

Run `pnpm rust:verify` after setup. It checks formatting, native and WASM Clippy, Rust tests, the reference cache, filters, both optimized JS targets, declarations, the example inventory and the opt-in hosts. The host tests need a C compiler for QuickJS. [CI](../.github/workflows/desktop-checks.yml) requires all three comparison targets. A focused check reports its selection and any extra fixtures needed for recovery or fresh IDs.

### Development loop

| Command from the repository root                          | Work performed                                                                                |
| --------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `pnpm rust:check`                                         | Check the portable data crate                                                                 |
| `pnpm rust:test --test all project4::`                    | Run one Rust integration suite. Omit the arguments for the data crate                         |
| `pnpm rust:parity --category midi`                        | Compare the selected native cases with TypeScript                                             |
| `pnpm rust:wasm --category midi`                          | Build development WASM and run Node for the same selection                                    |
| `pnpm rust:parity --target all --fixture "routed source"` | Compare a name substring on native Rust, optimized Node and Chromium                          |
| `pnpm rust:watch`                                         | Serialize data checks on edits. Ctrl+C stops the watcher                                      |
| `pnpm rust:ui` and `pnpm rust:ui:test`                    | Launch or test the separate [GPUI workbench](../apps/blue/README.md) with the shell's Cargo   |
| `pnpm rust:corpus`                                        | Check original and normalized example XML on native Rust and Node WASM without starting audio |
| `pnpm rust:verify`                                        | Run the complete portable and host checks without filters                                     |

Use `--target native|node|chromium|all` with `rust:parity`. Categories are `all`, `timing`, `project`, `midi`, `score`, `orchestra`, `blue-x7`, `playback` and `resources`. The project category covers base project cases. MIDI matches names across categories. A case-insensitive `--fixture` narrows the selection. Unknown categories and empty results fail. The watcher never starts the app or audio. It polls the source directories every 500 ms if native file notifications are unavailable.

Cargo owns Rust fingerprints. The parity runner builds [TypeScript](parity/reference-build.mjs) under `rust/target/reference`, checking inputs and output integrity on reuse. Focused checks use CommonJS. Full verification also builds ESM. Each run computes its expectations from the reference. Use one producer for each generated target in a checkout. Keep other worktrees' writable targets separate. With checks stopped, removing only the reference cache forces a rebuild. Development bindings live in `target/node-dev` under `rust`. Release output uses `target/node` and `target/web`.

For [local measurements](../openspec/specs/rust-development/evidence.md), run `pnpm rust:benchmark`. It alternates an equivalent MIDI edit in disposable copies and retains raw results under `rust/target/benchmarks`. Use `--scenario check,test,parity,wasm`, `--mode edit|clean|unchanged`, `--rounds`, `--warmups` and `--out` to customize a run. Scenarios `native`, `node` and `verify` run the larger suites. Clean runs start with empty build outputs and reuse installed dependencies. Allow several GiB of disk space. Collect timing separately from other builds.

## Project XML

The [sine example](../rust/fixtures/sine.blue) remains the smallest starting point. The model also reads nested scores, shared library objects, MIDI and markers, typed plugin data, arrangements, Blue Synth Builder, BlueX7, mixer routing, Blue Live and clip scenes. The [coverage matrix](../openspec/specs/csd-generation/evidence.md#coverage-and-boundaries) lists supported forms and limits. The [migration evidence](../openspec/specs/project-xml/evidence.md) records the limits.

Run `pnpm rust:corpus` for the read-only [inventory](../openspec/specs/project-xml/evidence.md#bundled-project-inventory) in native Rust and Node WASM. Add `--chromium` for the browser checks included in `pnpm rust:verify` or `--out <new-file.json>` for per-path results. All original paths and their TypeScript re-saves must load, save and reopen. The scan never requests script execution, media or playback. After building the Node bindings, run `node rust/parity/generation.mjs` for the separate realtime and disk CSD check without hosts. Full verification includes both checks. Two reviewed legacy Sound examples also compare realtime and disk CSD, playback metadata and Blue Live against TypeScript. The [private voice contract](../openspec/specs/csd-generation/evidence.md#private-machine-automation) describes the supported timing and mixer behavior. See the [separate CSD results](../openspec/specs/csd-generation/evidence.md#bundled-project-generation) for execution limits.

The [generation manifest](parity/generation-manifest.json) pins source digests, both complete output hashes or the exact first runtime diagnostic. Use `node --test rust/parity/generation.test.mjs` for the policy tests. After a release WASM build, `node rust/parity/generation.mjs --print-manifest` prints a candidate. [Compare by path](../openspec/specs/csd-generation/evidence.md#reviewing-a-generation-change) and review the changed outputs before accepting it. Aggregate counts cannot protect individual compositions.

A host supplies XML, a diagnostic label and a fresh ID prefix for each load. This distinguishes sessions and supplies missing parameter IDs. Check the report before using the document. Failed loads leave the last successful project available for recovery and block generation until a valid load. Saving returns an owned string and performs no file I/O.

### Native Rust

```rust
use blue_data::project::{ProjectDocument, ProjectEdit};

let mut doc = ProjectDocument::default();
let report = doc.load_xml(xml, "sine.blue", fresh_id_prefix);
assert!(report.ok, "{:?}", report.diagnostics);
let undo = doc.edit(ProjectEdit {
    instrument: None,
    title: Some("Rust & Blue".into()),
    score_text: Some("i1 0 2 660 0.25".into()),
}).unwrap();
let realtime = doc.to_csd().unwrap();
let disk = doc.to_disk_csd().unwrap();
assert!(realtime.contains("ksmps=64\n"));
assert!(disk.contains("ksmps=1\n"));
let saved = doc.project().unwrap().checked_save_xml().unwrap();
assert!(saved.contains("<title>Rust &amp; Blue</title>"));
doc.edit(undo).unwrap();
```

### Browser and Node

In Node, use `const { Project } = require('./rust/target/node/blue_data_wasm.js')` from the repository root and omit the web initialization. The following browser example expects a string named `xml` from the host.

```js
import init, { Project } from './blue_data_wasm.js';
await init();
const project = new Project();
try {
  const report = JSON.parse(project.loadXml(xml, 'sine.blue', crypto.randomUUID()));
  if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
  const undo = project.edit(JSON.stringify({ title: 'Rust & Blue', scoreText: 'i1 0 2 660 0.25' }));
  const realtime = project.toCSD();
  const disk = project.toDiskCSD();
  console.log(realtime, disk);
  const saved = project.saveXml();
  console.log(JSON.parse(project.inspect()).parameterIds, saved);
  project.edit(undo);
} finally {
  project.free();
}
```

`inspect()` returns a detached JSON projection of the title, first editable GenericScore, first assignment and ordered Master parameter IDs. For an empty arrangement, `arrangementId` and `instrumentText` are null. The legacy `edit()` accepts the title, score text or both and returns an unbound `ProjectEdit`. When applied, a score-text edit targets the first editable GenericScore at that moment. Keep the inverse only for immediate reversal. For targeted editing and history, use `scoreTargets()` and capture a revision-bound `patch()` when the draft opens. See [the editing lifecycle](../openspec/specs/project-editing/evidence.md) and [the JS caller](js/README.md). The host owns each handle and frees it once.

### Editing commands and target identity

Use the [typed document operations](crates/blue-data/src/project/operation.rs) when implementing a desktop editor. Bind a draft to its document, revision and opaque target at the start of the edit. Display names and row numbers are insufficient. A move preserves a placement key, while duplicating a placement creates a fresh key. [History](../apps/blue/src/history.rs) uses `submit(ProjectOperation)`, stores the returned inverse for a changed command, calls `replay` on that record for undo and compares `history_state()` with the saved state. A new revision can revisit a clean history state. Do not rewrite the revision of a stale request.

| Operation                            | Native request                | JS calls on the detached project wrapper                           |
| ------------------------------------ | ----------------------------- | ------------------------------------------------------------------ |
| Title, selected score, instrument    | `ProjectOperation::Text`      | `scoreTargets()`, `instrumentTargets()`, `patch()`, `applyPatch()` |
| Range and loop                       | `ProjectOperation::Transport` | `transport()`, `applyTransport()`                                  |
| Markers and grid                     | `ProjectOperation::Marker`    | `markerState()`, `applyMarker()`                                   |
| Position and duration                | `ProjectOperation::Placement` | `scoreTimeline()`, `applyPlacement()`                              |
| Create, duplicate or remove a phrase | `ProjectOperation::Structure` | `editableScoreLayers()`, `applyStructure()`                        |

Only `applyPatch()` and `applyTransport()` return public inverses bound to the document and revision. Drop any legacy `edit()` inverse after an intervening edit or load. If the first GenericScore is deleted, applying its legacy inverse can overwrite the next one. Marker, placement and structure calls return a change flag. See [JS types](js/index.d.ts) for exact return values and [desktop ownership](../docs/modularization.md#rust-and-gpui-ownership) for draft, publication and playback lifetimes.

### Unified Library storage

Run `pnpm rust:libraries:test` to run the native Rust `blue-host` Unified
Library and Blue Share integration tests (using disposable SQLite profiles and
an in-process loopback HTTP server), then exercise both clients against
the same disposable profiles. The comparison uses Node and the installed
workspace packages to run the Electron beta repository and XML codec.
The Rust application needs neither at runtime. For just the native tests,
run `cargo test --locked --manifest-path rust/Cargo.toml -p blue-host --features unified-library --test libraries`. The [desktop guide](../apps/blue/README.md#library-storage)
describes profile overrides and recovery.

#### Rehearse project and library rollback

The library comparison includes a [disposable rollback rehearsal](parity/rollback.mjs).
With workspace packages and the pinned portable Cargo dependencies cached, run just this
case from the repository root with `node rust/parity/library-interop.mjs --rollback`.
It uses the native project reader and SQLite test client plus the current Electron
TypeScript reader and repository worker. It sets `BLUE_VERIFY_USER_DATA_PATH` and
`BLUE_LIBRARY_LEGACY` to fresh test directories. No profile path or project argument
is accepted. The harness removes its temporary tree on exit.

Both clients close before backup and restore. The test preserves the original and
failed trial separately, checks the SQLite backup, and restores it with the matching
migration state, synthetic settings, legacy libraries, project copies, recovery copy
and referenced stereo WAV. It verifies hashes, duplicate nested instruments, unresolved
library XML and import history. Stale WAL and SHM sentinels stay with the failed trial.
The rehearsal covers data recovery. Installed upgrade and downgrade, real OS profiles,
native prompts, playback, performance and physical hardware still require the
[release checks](../openspec/specs/rust-development/migration-readiness.md#evaluation-and-rollback).

### Standalone resources

Call `read_resource_xml(xml, &source)` with a `ResourceSource`. On success, `ResourceLoad.value` holds a detached resource with `save_xml()` and optional `opcode_csd()`. WASM exports `readResourceXml(xml, JSON.stringify(source))` and returns a JSON string with the report and, on success, `xml` and optional `opcodeCsd`. For example, use `{ kind: 'udo', origin: 'blueShare', label: 'Gain', idPrefix: crypto.randomUUID() }`. Origins are `disk`, `library` and `blueShare`. Each call accepts one instrument, effect, soundObject, udo or preset payload, including a preset group. The host supplies the item and handles file or network access.

### Overlapping Track media audio comparison

Build the portable CLI with `node rust/toolchain.mjs portable build --locked -p blue-host`. With Csound 7 available to Blue Engine, run the opt-in comparison from the repository root.

```sh
BLUE_HOST_BINARY="$PWD/rust/target/debug/blue-host" \
BLUE_ENGINE_PATH=/absolute/path/to/blue-engine \
node rust/parity/scheduled-media-audio.mjs
```

The probe renders live Electron TypeScript and native Rust disk CSD for two overlapping Original-speed clips under a small tempo step and ramp. It compares the resulting PCM in a temporary directory. It also measures stereo timing, pitch and release samples for Sync and Re-Pitch between two tempo changes and checks both compilers reject changes moved inside the excerpt.

## Compatibility report

After `pnpm rust:verify` builds the comparison artifacts, run `node rust/parity/corpus.mjs --chromium --compatibility-out /absolute/new-report.json`. The output must be new. Results use original paths and SHA-256. Portable XML, canonical reload, the host-free disk and realtime manifest, opt-in Java and desktop evidence remain separate. The ordinary scan executes no project scripts.

For authorized Java measurements, first run `node rust/toolchain.mjs portable build --locked -p blue-host` to refresh the CLI. Supply `--java-jar /absolute/path/to/blue-java.jar` and one `--java-case` per explicitly authorized [reviewed input](parity/compatibility-java.mjs). A digest match identifies the reviewed bytes. It does not grant permission to run a script. The existing profile must include the adjacent Python library. [Measurements](../openspec/specs/host-execution/evidence.md#phase-129-project-compatibility) record the limited baseline.

To join desktop results, pass `--desktop-evidence observations.json` with `schemaVersion` 1 and a `projects` array. Each entry requires `path` and `sha256`. Optional `compile`, `playback` and `offlineAudio` objects each need a nonempty `evidence` reference and a `status` of `verified`, `failed` or `unavailable`. Supply a diagnostic for failed or unavailable steps. Omitted stages remain `not-run`. See the [report tests](parity/compatibility.test.mjs).

## CSD generation

Use `ProjectDocument::to_csd()` or `to_disk_csd()` for a loaded document. WASM exposes `Project.toCSD()` and `Project.toDiskCSD()`. Both profiles return complete CSD strings. They perform no file I/O, script evaluation or playback. Rust returns a `CompileError` with a project path and message. A WASM call throws an error with the same information. After a failed replacement, the previous XML remains available for recovery but both document methods refuse to compile until the next successful load.

The compiler applies numeric note processing, nested placement, render windows, tempo, routing and supported automation to disposable snapshots. Disk mode uses the disk audio settings and honors the option to render the entire project. Script sources and audio references can round-trip. Active sources requiring a host fail generation with a diagnostic. [Native tests](crates/blue-data/tests) run without Node or an audio device.

| Native method                  | WASM method                 | Result                                                                                      |
| ------------------------------ | --------------------------- | ------------------------------------------------------------------------------------------- |
| `to_realtime_playback_csd()`   | `toRealtimePlaybackCSD()`   | CSD, parameters, gates, panning and instrument bindings                                     |
| `to_blue_live_csd()`           | `toBlueLiveCSD()`           | Live startup CSD, bindings, MIDI targets and always-on notes                                |
| `to_runtime_score_csd(shared)` | `toRuntimeScoreCSD(shared)` | Startup, ordered events, targets and dependency signature for a scheduled or shared session |

Parse these three WASM results with `JSON.parse`. The host owns scheduling and playback. For a new render, `BlueData::table_numbers()` returns a fresh iterator of available positive function-table numbers. Use `reserve(n)` for extra explicit numbers. The WASM equivalent is `project.tableNumbers()` with `reserve(n)`, `takeNext()` and `free()`. Reservations never alter project XML.

### Exchange the Welcome composition

Use the GPUI and portable prerequisites above, with `BLUE_ENGINE_PATH` set to the local Blue Engine executable and Csound 7 available. Run from the repository root with a fresh, empty directory under the system temporary directory. The following commands use a POSIX shell.

```sh
export BLUE_WELCOME_EXCHANGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/blue-welcome-XXXXXX")"
node rust/toolchain.mjs gpui test --locked --bin Blue -- export_welcome_exchange --ignored
node rust/parity/welcome-exchange.mjs prepare
node rust/toolchain.mjs gpui test --locked --bin Blue -- receive_welcome_exchange --ignored
node rust/parity/welcome-exchange.mjs verify
```

Check that each Cargo invocation ran one test. The first recreates the GPUI workflow, including its recording, through simulated desktop input. The TypeScript stage uses Electron’s project history. The second GPUI stage receives the edit and separately edits the unmodified Electron save. Verification checks XML, both profiles and offline stereo samples. It runs only the reviewed CSD and WAV digests in a private render directory. Review differences before changing pins. The exchange directory retains the disposable XML, WAV and CSD for inspection. Remove that directory when finished.

Verification requires identical PCM through the last frame, checks the final 64 selected frames against the source tone and requires silence in the 30 frames of block padding. See [the earlier comparison](../openspec/specs/desktop-workbench/evidence.md#phase-332-exchange-the-welcome-composition) for the original overrun and separate live playback limits.

### Optional offline audio comparison

After `pnpm rust:verify`, set `BLUE_ENGINE_PATH` to an absolute path to the existing engine with Csound available. On Apple Silicon, run the following from the repository root.

```sh
BLUE_ENGINE_PATH="$PWD/native/blue-engine/dist/darwin-arm64/blue-engine" pnpm --dir rust/parity run test:audio
```

The [audio check](parity/audio.mjs) renders trusted fixtures including a line-controlled tracker, an automated Audio Machine and scripts to temporary stereo WAV files using TypeScript, native and Node WASM disk CSD. It compares PCM samples, checks gain and silence, and cleans up after itself. It does not open the audio device.

With the same prerequisites and `BLUE_ENGINE_PATH` set, run `node rust/parity/exchange-audio.mjs` from the repository root. It checks four reviewed projects, `mixer.blue`, `blueLiveMidi.blue`, `lineObject2.blue` and `pianoRoll.blue`. The original and three successive edits must match their disk CSD digests before rendering. Each edit compares stereo PCM from native Rust and Node WASM with live TypeScript. The check also measures changes in onset, release or gain. It ignores project command lines and removes its temporary files. Review source and CSD changes before authorizing further renders.

## Optional hosts and editing

The [host interface](../openspec/specs/host-execution/evidence.md) keeps both the parser and normal compiler independent of runtimes. A native caller can pass a callback to `ProjectDocument::compile_with_host(disk, host)` or use [blue-host](crates/blue-host/src/lib.rs). For typed PythonProcessor requests use `compile_with_host_options(disk, python_processor, host)` and enable the flag only when the host supports it. Each compile gets a fresh session. Only enable capabilities for trusted inputs.

Native project Play uses `blue_host::compile_playback_observed` to produce
one ordinary Playback plan, including its control definitions and optional
meter bindings, from the same compile. `blue_host::engine::EngineSession`
can run that plan on an owned Blue Engine server. The native adapter owns
engine transport and process access. See [GPUI project playback](../docs/blue-engine.md#gpui-project-playback).

```sh
pnpm rust:host --disk rust/fixtures/sine.blue > example.csd
pnpm rust:host --javascript rust/fixtures/scripted.blue > scripted.csd
pnpm rust:host --audio-root /path/to/assets /path/to/trusted.blue > trusted.csd
```

The command prints CSD to stdout. Diagnostics go to stderr. JavaScript and local WAV metadata require separate flags. The audio root resolves relative paths and limits the files available for metadata. The CLI does not invoke Csound or offer an external-command score runner. With a separate engine, Csound runs with the host user's permissions.

Browser and Node consumers can use the private [JS wrapper and type declarations](js/README.md), including stable, revision-bound [project UDO edits](js/README.md#project-udos). Hosts can supply script execution or resource lookup through an abortable session. Run `pnpm rust:measure-js` after `pnpm rust:verify` for load, save, compile, copying and disposal diagnostics. See [GPUI project opening and editing](../apps/blue/README.md#preview-and-edit-blue-projects).

### Trusted Java projects

For projects you trust, install Java 17 or newer and build the [separate helper](../packages/blue-java/README.md) using Maven. Keep the staged JAR beside its `pythonLib` directory. The script can read files, start processes and use the network with your permissions. Inspect the project before granting access.

```sh
pnpm --filter @blue/java-runtime build
jar="$PWD/packages/blue-java/target/distribution/blue-java.jar"
pnpm rust:host --java-jar "$jar" --disk /path/to/trusted.blue > trusted.csd
pnpm rust:ui --java-jar "$jar" /path/to/trusted.blue
```

`--java-jar` enables Jython 2.7 and Clojure for the selected project. Each compile creates a private helper on the first Java request. Its working directory is the project directory. No project-declared Maven libraries are downloaded. Missing libraries, invalid replies, rejected scripts, cancellation or timeout fail the current generation. CLI `--javascript` and `--audio-root` remain independent. In GPUI, Play can run project scripts. The explicit Python instrument Test command can also start a fresh helper for the selected source under the same project grant. See [Java execution evidence](../openspec/specs/host-execution/evidence.md#java-execution).

Ordinary verification uses deterministic host responses and requires no JAR. After `pnpm rust:verify` and the helper build, exercise the real runtimes and the optional offline engine path with the following commands.

```sh
BLUE_JAVA_JAR="$jar" node rust/toolchain.mjs portable test --locked -p blue-host -- --ignored
BLUE_JAVA_JAR="$jar" BLUE_ENGINE_PATH="$PWD/native/blue-engine/dist/darwin-arm64/blue-engine" pnpm --dir rust/parity run test:audio
```

## Verify ordinary realtime automation

Supply an absolute path to a freshly built [Blue Engine](../native/blue-engine/README.md#qualified-ordinary-startup), double-precision Csound 7 and an external libzmq 4.3.5 shared library. For example, on Apple Silicon with a configured debug build, run from the repository root.

```sh
cmake --build native/blue-engine/build-darwin-arm64-debug --target blue-engine test_automation_protocol test_csound_integration -j4
export BLUE_ENGINE_PATH="$PWD/native/blue-engine/build-darwin-arm64-debug/blue-engine"
export BLUE_ZMQ_LIBRARY=/opt/homebrew/opt/zeromq/lib/libzmq.5.dylib
native/blue-engine/build-darwin-arm64-debug/tests/cpp/test_automation_protocol
native/blue-engine/build-darwin-arm64-debug/tests/cpp/test_csound_integration --qualified-start-only
node rust/toolchain.mjs portable test --locked -p blue-host --lib engine:: -- --include-ignored
node rust/toolchain.mjs portable test --locked -p blue-host --test playback realtime_automation:: -- --ignored --nocapture --test-threads=1
```

The tests open a private IPC server with null output and a disposable
working directory. They measure the fixture's stereo master, compare disk
and frozen playback, test fresh and cut starts, and try a manual write
during paced playback. Supply `LIBCSOUND_PATH` for a non-default runtime.

The same native client serves GPUI project Play on macOS and Linux. It
resolves the public C ABI from a host-supplied
[libzmq 4.3.5 shared library](https://github.com/zeromq/libzmq/tree/v4.3.5)
(MPL-2.0). The local desktop bundle stages the separate engine executable.
It leaves the client-side shared library to the host. Keep the native
engine's [existing license and source obligations](../native/blue-engine/THIRD_PARTY_NOTICES.md)
for the code it ships.

## Offline native launcher

With rustup, the [portable](rust-toolchain.toml) or [desktop](../apps/blue/rust-toolchain.toml) release already installed, cached Cargo dependencies and the usual native build tools, compile [blue-dev](blue-dev.rs) once from the source root. Use any installed Rust compiler supporting edition 2024 for this bootstrap. Recompile after changing the launcher.

```sh
rustc --edition=2024 rust/blue-dev.rs --out-dir rust/target
./rust/target/blue-dev --help
./rust/target/blue-dev portable check
./rust/target/blue-dev portable test every_suite_is_listed
./rust/target/blue-dev gpui build
./rust/target/blue-dev gpui test reject_ambiguous_grants_and_compile_options_before_loading
```

On Windows use `./rust/target/blue-dev.exe`. Keep the executable in `rust/target` and invoke it from any directory. It reads only the selected project's pin, verifies the installed rustc and Cargo versions and runs Cargo in that project with its own `target/`. Both projects accept `check`, `build` and `test` with default features. Portable selects blue-data and blue-host. Only `test` accepts a single optional name filter. Check the passing test names as Cargo accepts a filter matching zero tests.

This trial uses `--frozen` (locked and offline). It requires a clean Cargo configuration and rejects compiler, rustdoc, wrapper, test runner, build-target and Cargo build-directory overrides. Keep the canonical `channel = "X.Y.Z"` line directly under `[toolchain]` in each pin file. Use the [standalone commands](#standalone-builds) for other distributions, configured Cargo environments and broader verification. Node, pnpm and the other project's compiler are unnecessary for the native loop. Desktop builds still use the local Rust crates.

To check the launcher itself, run `rustc --edition=2024 --test rust/blue-dev.rs --out-dir rust/target/launcher-tests` and then `./rust/target/launcher-tests/blue-dev`. On macOS, after staging new source files and provisioning both graphs as described below, `node scripts/rust-source-check.mjs --launcher` uses the existing isolated export harness to compile the launcher, run its tests, check both projects and confirm the two named tests actually passed. This separate rehearsal skips engine provisioning, WASM and bundle checks. Use the default rehearsal below for those.

## Standalone builds

The portable and desktop workspaces keep separate Cargo locks, targets and
[compiler](rust-toolchain.toml) [pins](../apps/blue/rust-toolchain.toml).
Install the toolchains used in CI without changing the rustup global default.

```sh
rustup toolchain install "$(node rust/toolchain.mjs portable --version)" --profile minimal --component rustfmt,clippy --target wasm32-unknown-unknown
rustup toolchain install "$(node rust/toolchain.mjs gpui --version)" --profile minimal --component rustfmt,clippy
```

With rustup proxies first on PATH, Cargo in each workspace follows that
workspace's pin. An unrelated Homebrew Cargo can ignore a rustup file.
For mixed installations, the root commands below locate a matching release,
check the components required by the command and report the effective tools
and lock digest. They use only Node built-ins. The same commands work without
`packages/`, `node_modules/` or pnpm. Install a C compiler for QuickJS and
the platform tools for GPUI. Use `node rust/bindings.mjs --setup` once for a
matching wasm-bindgen CLI or provision the exact CLI on PATH.

```sh
(cd rust && cargo build --locked --workspace && cargo test --locked --workspace)
node rust/toolchain.mjs portable test --locked --workspace
node rust/bindings.mjs
node rust/dev.mjs ui-verify
```

The binding command emits optimized Node and web builds in `rust/target/node`
and `rust/target/web`. In the full checkout, `pnpm rust:bindings` calls the same
generator. `pnpm rust:verify` also runs live TypeScript and browser comparisons.
Keep [shared tests](fixtures/README.md) and licensed reference projects available.

For a clean macOS rehearsal, provision both locked Cargo graphs, including the
Git sources, and the platform SDKs first. Stage new inputs in Git. Use the
verified engine artifact with adjacent `artifact.json` and an external CLI.
The script copies tracked working files to a fresh temporary tree. It denies
build subprocesses access to the checkout and Git worktrees, uses offline
external Cargo caches and requires fresh local targets. It rejects local Cargo
configuration overrides. Allow at least 12 GiB free. Use `--temp-dir` for
another volume.

```sh
(cd rust && cargo fetch --locked)
(cd apps/blue && cargo fetch --locked)
pnpm --filter @blue/engine-native verify
tools="$(mktemp -d)"
cp rust/target/tools/bin/wasm-bindgen "$tools/"
WASM_BINDGEN="$tools/wasm-bindgen" BLUE_ENGINE_PATH="$PWD/native/blue-engine/dist/darwin-arm64/blue-engine" node scripts/rust-source-check.mjs
```

Substitute the native target on an Intel Mac. The command verifies the supplied
engine and bundle, including deliberate missing fixture, missing executable and
changed notice checks. `--keep` retains the export for inspection.
`--desktop <retained-directory>` repeats only desktop checks against retained
sources. Use a fresh export for acceptance after any changes. The independent
source check has no Java requirement. See the [optional helper](../packages/blue-java/README.md)
for its separate build and provenance.

## Musical time

Tempo points retain authored BBT, BBST and BBF positions. Changing the meter
recomputes their beat positions. A beat-only tempo replacement can change the
value or curve at an existing musical anchor. It cannot move or delete that
anchor. Elapsed-time tempo positions still require an explicit clock rule.

### Native Rust

Depend on the `blue-data` crate directly. Reuse the immutable context across calls.

```rust
use blue_data::time::*;

let context = TimeContext::new(TimeSettings {
    sample_rate: 48_000,
    enabled: true,
    points: vec![TempoPoint { beat: 0.0, bpm: 120.0, curve: Curve::Constant }],
    ..Default::default()
}).unwrap();
let at = TimePosition(TimeValue::Bbt(2, 1, 480));
let result = context.resolve(TimeInput::Position(at), None).unwrap();
assert_eq!(result.frames, 108_000);
assert_eq!(context.musical_position(4.5).unwrap().bbt, (2, 1, 480));
```

### Browser and Node

Serve the generated files in `rust/target/web` together, with the WASM MIME type `application/wasm`. Initialize the web module once. In Node, load `TimingContext` using `require('./rust/target/node/blue_data_wasm.js')` and omit the initialization call.

```js
import init, { TimingContext } from './blue_data_wasm.js';
await init();
const context = new TimingContext(
  JSON.stringify({
    sampleRate: 48000,
    enabled: true,
    points: [{ beat: 0, bpm: 120, curve: 'CONSTANT' }],
  }),
);
try {
  const at = JSON.stringify({ Position: { Bbt: [2, 1, 480] } });
  console.log(JSON.parse(context.resolve(at, '24')));
  // { beats: 4.5, seconds: 2.25, frames: 108000, smpte: '00:00:02:06' }
  console.log(JSON.parse(context.musicalPosition(4.5)).bbt); // [2, 1, 480]
} finally {
  context.free();
}
```

The JS constructor takes JSON settings. Defaults are 44100 Hz, disabled tempo (60 BPM) and 4/4. Optional `meters` entries contain `bar`, `numerator` and `denominator`. Tempo points currently use resolved beats and outgoing `CONSTANT` or `LINEAR` curves. The first point anchors zero seconds. The forward calculation before that point and the numerically stable inverse follow TypeScript where Java differs.

`resolve` accepts a JSON `Position` or `Duration` wrapping `Beats`, `Seconds`, `Frame`, `Time`, `Bbt`, `Bbst` or `Bbf`. Musical positions count from one in the active meter, spans count from zero in the first meter. Ticks use 960 subdivisions and fractions use hundredths. The optional SMPTE label is independent of the audio sample rate. See [rates and rounding](crates/blue-data/src/time/smpte.rs). Errors throw in JS without invalidating the context. Each caller owns its handle and must free it once.

## Verification and local measurements

Use `pnpm rust:verify` for current counts and [dated parity evidence](../openspec/specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) for the last recorded run. Check project and standalone XML, rejection diagnostics, atomic replacement, identity, undo, redo and TypeScript cross-reading on native Rust, Node WASM and Chromium WASM. Compare complete realtime and disk CSD, playback and Blue Live results, and scheduled and shared startup where applicable. See [generation coverage](../openspec/specs/csd-generation/evidence.md#verification).

The timing suite uses the live TypeScript build and reviewed expectations. Compare frames, musical tuples and labels exactly. For beats and seconds allow absolute error up to `1e-12 * max(1, abs(expected))`. Error cases require rejection. Additional binding tests cover malformed input, independent contexts, recovery and use after release. The TypeScript reference is the checked-out source, initially `d88265794`. Java Blue `3ca3f4057` was consulted for behavior. Java does not run in this harness.

After the parity build, run `pnpm --dir rust/parity run measure` for local startup and timing diagnostics. See [earlier WASM measurements](../openspec/specs/rust-development/evidence.md#wasm-size-and-startup) and [host boundary measurements](../openspec/specs/host-execution/evidence.md#js-boundary-measurements) for the workloads, versions and results.

Run `node rust/model-measure.mjs /absolute/new-model-timings.json 20 3` from the repository root for opt-in native Rust and live TypeScript model timings. The report path must be new. The runner builds the pinned optimized Rust example, verifies reviewed inputs and exact XML and realtime CSD outputs, and records warm model intervals. See the [measurement scope and results](../openspec/specs/rust-development/evidence.md#phase-179-portable-model-measurements-and-retirement).

## Provenance

Run `pnpm rust:licenses portable` from the root and follow [the Cargo review procedure](../LICENSING.md#rust-dependency-and-bundle-review) for changes to this graph.

This workspace uses the [repository GPL-3.0-or-later default](../LICENSING.md). Adaptations of [Blue's TypeScript timing, project and CSD code](../packages/blue-data/src) at `d88265794` retain its [MIT notice](LICENSE-blue-data-MIT). SMPTE labels follow the [documented counting rules](../specs/115-smpte-timecode/public-calculation-basis.md). The 12TET default ratios reproduce the binary64 values emitted by the [TypeScript scale](../packages/blue-data/src/sound-objects/piano-roll/scale.ts) so they stay stable across targets. No Java source or project fixtures are bundled in the libraries.

The native and WASM builds embed the [crate-local BlueX7 orchestra](crates/blue-data/resources/blue-x7-modern/bluex7.orc), including six lookup tables from Google msfa, Copyright 2012 Google Inc. Keep the [MIT notice](crates/blue-data/resources/blue-x7-modern/LICENSES/MIT.txt), [Apache-2.0 license](crates/blue-data/resources/blue-x7-modern/LICENSES/Apache-2.0.txt), [attribution](crates/blue-data/resources/blue-x7-modern/ATTRIBUTION.md) and [provenance record](crates/blue-data/resources/blue-x7-modern/provenance.json) with distributions of either build.

The copy comes from [@blue/data at d88265794](https://github.com/kunstmusik/blue/tree/d88265794e336344e660acc28a00654d12b55b11/packages/blue-data/resources/blue-x7-modern). Update both copies together, keeping the Rust attribution link relative to its bundled license. Run `node --test rust/parity/blue-x7.test.mjs` from the repository root to check for drift. Building the libraries requires only the Rust copy.

The reader uses [roxmltree 0.21.3](https://crates.io/crates/roxmltree/0.21.3) under [MIT](licenses/roxmltree-MIT.txt). Its tree credits [ego-tree](https://github.com/causal-agent/ego-tree), with the [ISC notice](licenses/ego-tree-ISC.txt) from [0.6.3](https://crates.io/crates/ego-tree/0.6.3). The writer uses [ryu-js 1.0.4](https://crates.io/crates/ryu-js/1.0.4) for JavaScript-compatible decimal formatting under [Boost 1.0](licenses/ryu-js-BOOST.txt). Retain those notices and upstream copyrights, including Copyright 2018 Ulf Adams in the numeric conversion sources, with redistributed sources.

[Serde 1.0.230](https://crates.io/crates/serde/1.0.230) supplies derives. The core, adapter and native test host use [serde_json 1.0.157](https://crates.io/crates/serde_json/1.0.157). The WASM adapter and generated JS use [wasm-bindgen 0.2.131](https://crates.io/crates/wasm-bindgen/0.2.131) and its [matching CLI](https://crates.io/crates/wasm-bindgen-cli/0.2.131). All four offer MIT or Apache-2.0. [Cargo.lock](Cargo.lock) pins library dependencies. Before distributing builds, include corresponding source, license texts, copyrights and notices, including Unicode-3.0 for applicable unicode-ident material. Recheck transitive licenses with `cargo metadata --locked --manifest-path rust/Cargo.toml --format-version 1`. The build-only CLI has its own upstream lockfile.

The native host, including the GPUI build, links [rquickjs 0.15.0](https://github.com/DelSkayn/rquickjs/tree/65683b3eb73a1818287357ddf2c3fddd23d281d4), including core and sys under [MIT](licenses/rquickjs-MIT.txt). Its bundled [QuickJS-NG](https://github.com/quickjs-ng/quickjs) comes from the locked sys crate. Retain the [QuickJS license](licenses/quickjs-ng-MIT.txt) and file-specific notices including Charlie Gordon through 2025. Keep the [Zlib notice](licenses/foldhash-Zlib.txt) for [foldhash 0.2.0](https://crates.io/crates/foldhash/0.2.0). See the [host inventory](../openspec/specs/host-execution/evidence.md#provenance) for the remaining dependencies.
