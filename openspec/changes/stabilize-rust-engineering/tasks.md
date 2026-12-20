# Phase 65.5 tasks

Start with the baseline. The build, editor and measurement owners can then proceed independently. Keep the same input bytes and toolchain within each experiment. Coordinate changes to shared fixtures, CI and commands with the integration owner.

## 1. Reproduce current behavior

- [ ] 1.1 Build owner — At the implementation base, record effective Cargo, compiler, rustfmt, Clippy and wasm-bindgen paths and versions in both workspaces and CI. Confirm targets and locked dependency minimums. Repeat with rustup and Homebrew first on PATH.
- [ ] 1.2 Measurement owner — Use `rust/benchmark.mjs` and the desktop build to record cold and warm incremental compile, test link, focused execution, binding generation and startup samples. Document the environment and reproducible commands in `openspec/specs/rust-development/evidence.md`.
- [ ] 1.3 Editor owner — Capture current history behavior and notification counts in `apps/blue-gpui/src/workbench/timeline/tests/redraw.rs`, Mixer and effect tests. Include linked gates, group rename, enablement, unrelated effects, pan, sends, meter frames, drag and selection.
- [ ] 1.4 Integration owner — Update `AGENTS.md`, `rust/AGENTS.md` and `apps/blue-gpui/AGENTS.md` with the functional design, hybrid history, projection dependency, ownership, testing and naming rules in the design. Preserve licensing, model neutrality and existing review requirements.

## 2. Reproducible checks and fixtures

- [ ] 2.1 Build owner — Align workspace toolchain declarations, `rust/dev.mjs`, `scripts/rust-licenses.mjs`, `apps/blue-gpui/macos.sh` and `.github/workflows/rust.yml`. Check effective tools and reject a deliberate version or target mismatch with an actionable message. Document direct and wrapper commands.
- [ ] 2.2 Build owner — Separate standalone Node and web WASM binding generation from `rust/parity/build.mjs` reference setup. Test a mismatched CLI and absent workspace JS dependencies. Retain the complete `pnpm rust:verify` command.
- [ ] 2.3 Desktop owner — Add `pnpm rust:ui:verify` or an equivalent documented entry point and align desktop CI. Include locked ordinary tests plus default and zoom-probe Clippy and builds. Preserve fast focused commands and optional audio.
- [ ] 2.4 Fixture owner — Record sources, digests, relative paths and licenses. Share the sine, target, BSB, Mixer and scripted fixtures under `rust/fixtures`. Update consumers, tests, package inputs and maintained references. Include relocated inputs, toolchain files and scripts in the copy list of `rust/benchmark.mjs`. Confirm no skill or Electron path is required by ordinary checks. Preserve the example corpus.
- [ ] 2.5 Portable owner — Split `rust/crates/blue-data/tests/piano_roll.rs` by behavior with ordinary module declarations. Verify discovery and behavior against the old case list. Review `project/mod.rs` BSB re-exports for an explicit compatible list and check existing consumers.

## 3. Standalone optional Java

- [ ] 3.1 Java owner — Update `packages/blue-java/pom.xml` and `JythonPackagedLibraryTest`. In a helper-only export without old targets or Electron run clean Maven tests, package and verify. Check the produced jar, Python tree, notices, sources, license texts and relative links after assembly. Test missing, additional and damaged files.
- [ ] 3.2 Packaging owner — Give Electron a staging step before CI and local packaging checks. Test without tracked staging inputs in a disposable copy. Verify complete byte equality, helper startup and unchanged release defaults including CLI packaging and `scripts/npm-smoke/cli.mjs`. Confirm Maven never writes into Electron assets.
- [ ] 3.3 Host owner — Replace hard-coded paths in `rust/crates/blue-host/tests/java.rs`, `src/java/transport.rs` and related opt-in commands with documented `BLUE_JAVA_JAR` test configuration. Verify trusted sessions against the distribution, absent and broken helpers, timeout and cancellation. Retest load, save and runtime refusal without `--java-jar`.

## 4. Editor coordination

- [ ] 4.1 Workbench owner — Add competing draft tests in `apps/blue-gpui/src/workbench/` for Save, publication conflicts, selection changes, local and project undo, redo branches, IME, Escape and blur. Cover delayed callbacks after docking, frame replacement, close and stale revisions.
- [ ] 4.2 Workbench owner — Consolidate preparation and publication decisions in `workbench.rs`, `score_panel.rs` and `mixer/drafts.rs`. Preserve per-editor validation, both recoverable drafts on rejection, accepted edits before failed save and invalidation before blocking publication. Assert exactly one semantic commit per accepted gesture and no history for cancellation.
- [ ] 4.3 Desktop owner — Verify change-driven invalidation across commit, undo, redo and playback against 1.3. Fix proven redundant work without weakening revision guards. Confirm zero Score reconstruction from unrelated Mixer edits and transient meter updates.
- [ ] 4.4 Desktop owner — Extract panel setup from `Workbench::new` following `workbench/arrangement.rs`. Exercise Window commands, repeated reveal, independent projects, detachment, fullscreen, restoration, listener teardown and shutdown. Preserve shortcuts, draft ownership and Player identity.
- [ ] 4.5 Architecture owner — Inspect history, project session and file dependencies including wildcard imports. Compare incremental cost and test link data with 1.2. Record the decision about a headless library. If justified, isolate the pure boundary and rerun API, save and recovery tests in a separate reviewed batch.

## 5. Effects experiment

- [ ] 5.1 Measurement owner — Add an opt-in repeatable workload for the insert study, a licensed project with multiple effects and a deterministic large nested effect. Record input sizes, digests, operation sequence, sample counts and a verified baseline with the current boxed implementation.
- [ ] 5.2 Portable owner — Test stable identities and allocation, monotonic revisions, immutable prior snapshots, isolated same-name drafts, order, bypass, automation, XML and CSD. Include an invalid last batch member, cancellation, no-op and rejected edits with redo available, savepoint replay and a divergent branch.
- [ ] 5.3 Portable owner — Implement a real candidate with shared active and inverse effects in `project/mixer/{effects,editing,effect_editing}.rs`. Validate each intermediate state before publishing a detached candidate. Verify `ProjectDocument::submit`, private inverse replay and the identity index. Compare a boxed candidate with matching batch behavior to isolate the source of improvement.
- [ ] 5.4 Measurement owner — First verify native, Node WASM and Chromium correctness for each variant. Measure document clones separately from detached projections, first write and bypass with and without retained readers, bypass no-ops, forward single and batched edits, live bytes after 1,000 effective undoable edits, undo, redo and memory after releasing history. Measure CSD generation independently. Retain only native history and the current document for live-byte comparisons. Include WASM forward edits and report unsupported counters and JS overhead separately.
- [ ] 5.5 Desktop owner — Measure `workbench/effects/definition.rs` draft creation, whole-document copy cost, GPUI input to a verified paint of the expected revision and redraw counts. Label the scheduling proxy. Confirm independent same-name controls, cancellation, external edits, reorder, bypass, removal, save and replay through `ProjectHistory`.
- [ ] 5.6 Integration owner — Repeat comparable runs, record uncertainty and choose retain, refine or revert. Remove discarded runtime paths, retain reproducible variant revisions or patches plus the harness and rerun ordinary correctness and adapter checks on the selected version. Record a separate assessment of read-only generation snapshots, failed loads and stale completions.

## 6. Isolated acceptance

- [ ] 6.1 Build owner — Automate a clean source export with no checkout fallback, external links, `packages/`, `node_modules/`, skill fixtures or old targets. Provision external Cargo registry and Git inputs. Clear compiler and target overrides. Verify an intentionally missing required fixture fails by name. In fresh independent targets run locked library and blue-host builds, ordinary portable tests, standalone WASM binding generation and locked GPUI builds and headless tests.
- [ ] 6.2 Packaging owner — Stage the macOS app from clean workspace-local targets in the export with an explicit verified engine outside the checkout. Check both executables, plist, icon and all notice bytes. Verify a nonexistent explicit engine path and a damaged notice fail clearly. Reconfirm vcpkg, SDK and artifact verification remain intact.
- [ ] 6.3 Integration owner — Reconcile the full checkout’s 134 path identities and 77 originals with the manifest, including ten Electron-only originals. Document archive prerequisites, licenses, live TypeScript source and lockfile, matched captures and delivery-script path checks. Keep Electron and existing release defaults in place.

## Delivery

- [ ] 7.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked desktop entry point, engine and cross-runtime offline audio checks, optional Java checks with the staged distribution, `pnpm test:governance`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Compare final development-cycle measurements with 1.2 separately from correctness.
- [ ] 7.2 Licensing — Review fixture and helper provenance, source redistribution and packaging scopes. Verify both locked inventories with `pnpm rust:licenses`, Java and Electron staging and the macOS notice checks.
- [ ] 7.3 Review — Independently review the integrated source export, rollback, drafts, callbacks, evidence and effect experiment. Resolve findings and rerun affected checks before committing each batch.
- [ ] 7.4 Evidence — Record reproducible results, versions, failed experiments, decisions and remaining limitations in `openspec/specs/rust-development/evidence.md`. Update affected capability evidence, both READMEs and the roadmap. Confirm no visible regression in the docked and floating reference workflows.
