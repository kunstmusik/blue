# Machine Consolidation Validation Guide

Use this guide to verify Machine migration, editing, generation, and resource transfer. Start with the focused cases, then run the package and workspace checks.

## Prerequisites and baseline

Use the feature worktree and the repository's supported Node/pnpm versions. Java-backed cases require Java 17+, Maven for source builds and the bundled helper/script libraries. Csound is required for end-to-end audio compilation. Install the workspace dependencies before running tests.

```sh
pnpm install --frozen-lockfile
pnpm --filter @blue/data test
pnpm --filter @blue/cli test
```

Capture current legacy fixtures and output at baseline `8c88872e` before changing loaders. Keep original input bytes and generated artifacts outside canonical projects. Derive deterministic synthetic expectations from the current Sound/ObjectBuilder behavior. Use semantic invariants for random PMask output rather than asserting a random note count.

### Local baseline capture (2026-11-04)

A clean archive of `8c88872e755e9b5b2050c226bd713e821b197765` and its original input bytes is at `/private/tmp/machine-consolidation-baseline-8c88872e/repo` on the setup machine. The baseline CLI JavaScript bundle compiled all six inventory projects; their CSDs and loader logs are in the sibling `generated/` directory. Csound 7.0 syntax checks passed for all six. The supplemental local `partikkel_sound.blue`, Java CSD and a TypeScript-generated CSD were also copied there. These are temporary local artifacts, not durable acceptance fixtures or audio comparisons.

The complete CLI build initially failed because Maven could not create its `~/.m2` artifact lock; a retry with a temporary Maven cache was stopped after producing no output for more than 30 seconds. The initial four Java-backed project captures used the pre-existing local `packages/blue-app/assets/java/blue-java.jar` (SHA-256 `88872418f5e6f4183ed9a5e34a5ec6f766e4257c83fb652ecd15fdc9564f3962`) with the archived revision's Python library. That prebuilt helper is not proven to originate from the archived revision. An offline clean build from the archived Java source subsequently succeeded with a writable clone of the local Maven cache; its helper SHA-256 is `d0672a55b5bb6aa4b84165b6b70cf6bd24c74e363b83904e20876fe32d3a0c45`, and the build log is in `generated/archived-helper-build.log`. The feature-specific conversion tests still need to cover the additional synthetic resource cases in the XML contract.

Using that verified archived helper and archived Python libraries for all runs, the four Java-backed inventory projects compiled from the baseline source, current source, and the current canonical save/reopen. All 12 resulting CSDs passed Csound syntax checks. `objectBuilder.blue` produced byte-identical CSD across all three runs. For `surfaces.blue` and `phenomena.blue`, all score fields except randomized durations matched; `objectBuilder2.blue` produced different random PMask event counts. All four retained byte-identical `<CsInstruments>` sections, including global code, UDO definitions and calls, instrument code, mixer routes, and orchestra tables. Non-note score content, score tables, mixer schedules and static automation-variable bindings matched; instrument target sets were identical and note timings were finite. The original input bytes matched `git show 8c88872e`; the scripts, logs and comparison summaries are retained in `verified-run.py`, `verified-check.py`, `verified-routing-check.py` and `verified-current/` under the temporary capture directory. Across these 12 CSDs, no generated `;Param:` automation instruments or dynamic assignments to `gk_blue_auto*` were emitted: `surfaces` and `phenomena` had only two and five static initializations respectively, and the two ObjectBuilder examples had none. Therefore these projects provide no generated dynamic parameter-curve schedules to compare. The PVOC baseline-envelope assertions and its audio comparison exercise dynamic automation; the later hybrid/occurrence cases still require separate coverage. Audible equivalence for the four Java-backed projects was not checked.

Csound 7.0 (double precision, commit `f9434ffc51954b20314352e1620e19cc5ec67185`) rendered the captured baseline and current CSD for `lineObject.blue` and `pvoc2.blue` on this host with `csound -d -m0 -W -f -o <output> <csd>` from their respective example directories; all four renders exited successfully, and the PVOC renders loaded the bundled `hellorcb.pvx`. The 44,100 Hz stereo float sample data matched exactly for each pair: 770,372 samples for LineObject and 1,960,454 for PVOC, with zero maximum and RMS difference. The rendered files and comparison report are under `current/recheck-*.wav` and `generated/audio-comparison.txt` in the temporary capture directory. This compares only these two captured deterministic projects, not random generators or every supported routing path.

### Portable synthetic baseline expectations

The following in-tree, programmatically constructed fixtures and assertions are preserved in the archived baseline. They use no local Java reference files and can be rerun in CI. Seven focused data suites passed (116 tests) against the archived revision; the command output is in `generated/synthetic-tests.log`. These tests establish only the cases they assert, not the full Machine acceptance matrix.

- `packages/blue-data/src/sound-objects/sound.test.ts`: plain and nested BSB XML, one generated note and arrangement instrument, saved widget/parameter identity, nested scaling, repeated-envelope phase and selected-range seek. For example, the scaled repeat fixture expects note spans `[25, 8]`, `[33, 8]`, `[41, 4]`; the selected range expects `[0, 3]`, `[3, 1]` and initial automation value `200`.
- `packages/blue-data/src/sound-objects/object-builder.test.ts`: an inline legacy external ObjectBuilder retains `EXTERNAL`, command `python $infile`, and its authoring lock across save, with copy coverage for code and language.
- `packages/blue-data/src/sound-objects/sound-object-library.test.ts`: inline library graphs resolve forward references before publication and retain `lib_1` across save/reload; failed acceptance does not publish reference identities.
- `packages/blue-data/src/sound-objects/sound-occurrences.test.ts`: a mixed graph with an empty nested Instance retains its active Sound.
- `packages/blue-data/src/instruments/blue-synth-builder/xml-contract.test.ts`, `bsb-identity.test.ts`, and `bsb-resolution-parity.test.ts`: inline BSB/preset fixtures cover independent identity handling, conflict rejection, whitespace, exact resolution such as `0.10`, and existing parameter resolution across synchronization. They do not establish preservation of unmatched parameters; the prerequisite regression must add that coverage.

## Focused implementation checks

The following filenames are planned. Introduce them at the lowest practical model/bridge seam when existing suites do not already cover the required behavior.

```sh
pnpm --filter @blue/data exec vitest run src/sound-objects/machine.test.ts src/sound-objects/machine-xml.test.ts src/sound-objects/sound-occurrences.test.ts
pnpm --filter @blue/app exec vitest run src/shared/score-machine-history.test.ts src/renderer/tests/machine-editor.test.tsx
```

Use [the XML contract](contracts/machine-xml.md) for field and conflict cases, [the generation contract](contracts/generation.md) for grouping/targeting and [the editor/history contract](contracts/editor-and-history.md) for mutation coverage. Add boundary tests to the existing resource, registry, runtime, preview/freeze and Live suites rather than duplicating full harnesses.

## Legacy project acceptance inventory

| Input                                                  | Observable result                                                                                                                                                             |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `examples/soundObjects/lineObject.blue`                | Plain historical Sound instrumentText becomes one-note Machine. Companion LineObject tables are present and Csound initializes them.                                          |
| `examples/techniques/pvoc2.blue`                       | Three private Machines retain embedded pan_gm2 UDOs and compile with correct opcode references.                                                                               |
| `examples/soundObjects/objectBuilder.blue`             | Python/External mapping, literal widget substitution, original muting and arrangement targets survive. CMask remains an optional external tool for its authored muted layers. |
| `examples/soundObjects/objectBuilder2.blue`            | PMask/line controls, presets and Python execution survive canonical save/reopen.                                                                                              |
| `examples/techniques/surfaces.blue`                    | Existing Python/ObjectBuilder composition remains valid.                                                                                                                      |
| `examples/pieces/stevenYi/04_phenomena/phenomena.blue` | Nested generators and historical ObjectBuilder resources retain accepted content and target behavior.                                                                         |
| Original synthetic resources                           | Standalone/library/BlueShare-shaped/frozen/Live roots, differing locks, nested enabled=false, unmatched parameters and exact resolution preserve all supported data.          |
| Local `~/work/blue/demo2026/partikkel_sound.blue`      | Supplemental comparison with partikkel_sound_java.csd for private notes, global tables and routing. CI uses an original portable equivalent.                                  |

For each supported input, load, inspect Machine mode/template/identities, render, save to a new destination, reopen, and render again. Original source bytes and active library records must remain intact. Compare note starts/durations, ordinary and self instrument destinations, global/UDO/table presence, automation phase and mixer associations. Class-label and canonical XML changes are intentional. Other exact fixture contracts remain enforced.

The ordinary `machine-xml.test.ts` suite also renders the four Java-backed projects before and after canonical save/reopen with an injected deterministic fake Java client. The fake returns two original synthetic notes and records source, duration and command requests; tests require the same request sequence, full CSD, target intent and table/UDO/mixer fragments on both sides. This proves round-trip dispatch and transformations for those synthetic events, not execution of the authored scripts or host project-directory/session bindings; the verified-helper checks above cover the authored scripts on this host.

The six listed example projects have empty SoundObject libraries and contain no library reference IDs, so they cannot themselves validate shared Machine references. The portable synthetic case in `packages/blue-data/src/sound-objects/sound-object-library.test.ts` checks that two Instances retain the same converted Machine and independent starts at beats 1 and 3 after canonical save/reload. This verifies reference identity and placement, not the overlapping runtime-envelope scenarios in the next section.

## Hybrid and occurrence acceptance

1. Select Both output and create three self-directed notes at different internal starts plus one ordinary instrument-1 note. Confirm the editor shows one shared control/preset collection and no extra automatic clip-length note is emitted.
2. On a SoundLayer, verify the ordinary note uses arrangement 1. On a Track with an assigned instrument, verify only the ordinary note is retargeted. Confirm one private instrument and parameter set for the self group.
3. Put the Machine in the SoundObjectLibrary and make two overlapping Instances on different Tracks. Give each at least three repetitions. Verify six independent private groups and the correct two mixer associations.
4. Add nested scaling, a short repeatPoint and classic overlap. Check that all notes of each copied group share one envelope while adjacent groups remain independent.
5. Start playback inside a repetition, then bound the render end inside another. Verify curve phase and speed against full playback. Include NONE leading silence/tails and processor timing edits.
6. Mix AudioFile and frozen file content into the same library graph. Verify file seek and note extent for NONE, SCALE, REPEAT and selected-range wrappers, including a nested empty Instance.
7. Reorder, copy, filter and retarget notes with a Python processor. Ordinary numeric collisions must not acquire self ownership. Removed self groups allocate no private resources.
8. Use a counting script to confirm one evaluation per source request despite repeat and range processing. Rerender twice and compare deterministic output and unchanged source XML.

## Output selection acceptance

| Output | Required evidence                                                                                                                                                                                               |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Audio  | One automatic embedded-instrument note. A retained throwing script, unavailable Java language and Java-backed Machine-local processor chain remain inactive. Outer processing still works.                      |
| Score  | Ordinary numeric/named targets keep ObjectBuilder placement behavior. The retained private instrument, global sections, UDOs, always-on text and automation emit nothing. Unresolved self output fails clearly. |
| Both   | Self-only, ordinary-only, mixed and empty output work for note text and script sources. Count exact notes and private groups; no automatic duration note or fallback is added.                                  |

Switch between all three choices while retaining source kind, language, source text, commands, private content, parameters, presets and identities. Changing source kind must not change output selection. Check save/reopen and commit→undo→redo for each transition, including timing defaults when leaving Audio. Clip mute remains independent. A Score Machine with a retained private template is still eligible for Live Space.

## Editor, history and failure acceptance

Create, edit, switch output, select score source, edit controls/presets/code/curves and insert a shared resource. For each mutation class, verify commit→undo→redo content, identities, references, ordering, dirty state and runtime reconciliation. Verify BOTH/SCRIPT(REPEAT + repeatPoint) → AUDIO → save/reload → BOTH retains its source and authored timing, including through the deprecated Sound adapter. Verify tab/popout session state is absent from project XML.

Preview and cancel, freeze and restore, then save/reopen. Verify the original Machine and library links are intact. Try changing a Machine referenced from Live Space from SCORE to AUDIO/BOTH and check atomic rejection with the placement reason. Score-only Live generators must still trigger normally.

Reject contradictory legacy language/instrument forms, duplicated canonical members, malformed note text and reserved-name/self-target conflicts. Simulate missing Java, failed scripts, failed external commands and unavailable audio files. Existing output files, active projects and libraries must remain intact on failure. Valid saved Machine content must remain loadable without those runtimes.

## Host and end-to-end checks

```sh
pnpm --filter @blue/data build
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app typecheck:renderer
pnpm --filter @blue/app test
pnpm --filter blue-cli build
node packages/blue-cli/dist/blue-cli.cjs compile -p examples/soundObjects/objectBuilder2.blue -o /tmp/machine-objectbuilder.csd
csound -n -d -m0 /tmp/machine-objectbuilder.csd
pnpm test
pnpm lint
git diff --check
```

The `/tmp` example is a local POSIX run. Automated tests build paths with path.join/os.tmpdir, include synthetic Windows paths, inject host errors and run native Windows CI for path-sensitive coverage. Validate macOS, Windows and Linux host preparation through the repository's supported runners. Use the normal Electron launch workflow for manual editor and popout acceptance.

No new speed acceptance claim is made. Counting generator and resource allocations belongs in ordinary correctness CI. If measurements are needed, use the existing opt-in commands and evidence procedure in `docs/performance-testing.md` on a controlled reference machine.

## Implementation acceptance record (2026-11-05)

Desktop acceptance follow-up: `pnpm --filter @blue/app build:renderer` passed, including bundled main and preload outputs. After the sandboxed Electron launch aborted with SIGABRT, the approved desktop-access retry started Blue using `BLUE_VERIFY_USER_DATA_PATH=/private/tmp/blue-machine-desktop-acceptance`. The initial locked-desktop blocker was resolved by the owner. Its log is `/private/tmp/machine-desktop-app.log`.

Implementation is complete in the `machine-consolidation` worktree. Acceptance results and scoped desktop/platform exceptions are recorded below. Desktop interaction verified New Project, the single Machine creation choice, default Audio generation, Both with an independent Note text source, two self notes sharing instrument 1 plus an ordinary instrument-7 note, floating/docking the editor with retained source, changing output in the popout, contextual rejection of self targets in Score, and retained inactive note text when returning to Audio. Audio audition entered the starting state, completed a four-second Csound performance on MacBook Pro Speakers and shut down cleanly. The default template was silent; no audible-quality assessment is claimed. History, library cancellation, resource, six-group and legacy-inventory scenarios are covered by the automated matrix above; additional desktop cancellation and freeze checks are recorded below. Native Windows/Linux runs remain an environment limitation rather than a passing claim.

| Check | Result |
| --- | --- |
| Full `pnpm test` | Passed: data 3,371 passed / 5 skipped; app 5,908 passed / 15 skipped; CLI 23 passed; engine client 47 passed; Java tests passed; native engine 14 tests passed; repository script checks 72 passed. |
| Additional CLI permission regression | Passed after the workspace run: all 7 CLI unit tests, including injected EACCES before output creation and synthetic Windows diagnostic paths. |
| `pnpm lint` | Passed, including renderer typography, ESLint, package checks and Prettier. |
| Data build; main/preload builds; renderer typecheck | Passed. |
| Built CLI legacy acceptance | Compiled `examples/soundObjects/objectBuilder2.blue` with the worktree-built Java helper; Csound 7.0 syntax check passed for `/private/tmp/machine-consolidation-objectbuilder2.csd`. |
| Whitespace | `git diff --check` passed. |
| Native Windows/Linux | Not run on this macOS host. Existing synthetic path cases and injected host errors passed; these do not establish native Windows/Linux acceptance. |

The workspace run used `MAVEN_OPTS=-Dmaven.repo.local=/private/tmp/machine-consolidation-baseline-8c88872e/maven-repository` because the default Maven cache lock is outside the writable sandbox. It used `BLUE_ENGINE_PATH=/Users/stevenyi/work/blue3/native/blue-engine/dist/darwin-arm64/blue-engine` for app integration. The workspace run also built and passed the worktree's native engine tests. Logs are temporarily retained in `/private/tmp/machine-consolidation-workspace-test.log` and `/private/tmp/machine-consolidation-lint.log`.

Automated occurrence checks cover six private groups across two Tracks, partial/classic repetitions, nested scale/repeat, selected-range envelope phase, NONE tails, mixed file/frozen seeks, Python provenance, exactly-once generation and Pattern-cell groups. Pattern-hosted Java generators now use asynchronous compilation and participate in runtime detection. Authored bracket expressions reject invalid arithmetic before legacy sanitization.

Library draft previews compile a detached project from the current unsaved draft, await pending draft edits and stop their own audition on editor close. Timeline Instances audition their selected placement. Library usage previews include Track, Pattern, frozen, Live and library-owned references. Deletion removes ordinary timeline/Track and Live placements through history; references inside Pattern templates, frozen originals or other library definitions reject deletion atomically with their locations, requiring those references to be removed first. Canonical Machine payloads, including nested payloads, are explicitly rejected by Java-format library export before any destination changes.


## Convergence acceptance (T055–T058, 2026-11-05)

Audition ownership now belongs to the individual Machine editor. Timeline, Instance and library editors release their own audition on close or retarget; an unrelated editor cannot stop it. A cancelled draft preparation, pending patch flush, or late audition IPC success/error cannot revive or overwrite another audition. Live clipboard insertion reports the private-instrument restriction before changing a cell or its selection. Audio hides inactive local timing/repeat/processor controls while retaining authored values; outer Instance placement controls stay available.

The desktop run found that new SoundObject layer groups retained an optimistic renderer ID after commit. Subsequent Machine insertion used that ID and never reached the canonical project. Creating any layer group now refreshes its canonical identity. The regression passed, and a fresh application session verified adding a SoundObject group, immediately inserting a Machine and opening its working editor without a save/reload workaround.

| Desktop scenario | Observed result |
| --- | --- |
| Audio on Track | Created default Audio Machine; audition started through the native engine; closing the editor returned transport to Play. |
| Audio on SoundLayer | Created a SoundObject group and Audio Machine, opened its editor, started playback and used Stop audition. |
| All output transitions | Exercised Audio→Score→Both→Audio→Both→Score→Audio, then returned to Both; each selected value appeared in the editor. |
| Audio inspector | Name, start, duration and color remained available; Machine-local time behavior, repeat point and note processors were absent. |
| Close/cancel | Set a SoundLayer Machine to 60 beats, started audition and closed its editor. Transport returned to Play well before the duration elapsed; engine log recorded `stop: OK`; the inspector retained 60 beats. |
| Freeze/restore | SoundLayer Audio Machine froze to `freeze0.aif` with Complete status and displayed `F: Machine`; Unfreeze completed and restored the Audio Machine editor. |
| Hybrid generation/playback | Both + Note text with two self notes generated `i1 0.63 2` and `i1 2.63 2`; audition entered the native playback path and editor closure released it. Earlier mixed-target generation also retained ordinary instrument 7. |
| Editor popout | Prior desktop pass verified float/dock and retained content/output changes in the popout. |

Desktop checks used disposable profiles `/private/tmp/blue-machine-desktop-convergence` and `/private/tmp/blue-machine-desktop-acceptance`; the saved fixture is `/private/tmp/machine-desktop-convergence.blue`. Engine logs are `/private/tmp/machine-desktop-convergence.log` and `/private/tmp/machine-desktop-convergence-recheck.log`. No user project was edited.

Scoped desktop exceptions: the silent default instrument establishes compilation, routing and engine lifecycle, not audible envelope quality. Shaped-envelope listening, library-draft close during Java preparation, and unrelated-editor/popout ownership races were not separately driven through the desktop; deterministic generation, ownership and pending-start regressions cover those contracts. Native Windows/Linux execution remains unperformed on this macOS host; synthetic paths are not native acceptance.

Convergence validation: 175 focused editor/Live/inspector/history/playback tests passed; all 56 patch-queue tests passed after the group-identity fix. The full app run passed 5,918 tests with 15 skipped across 543 files before that final one-line queue fix; its affected queue suite passed afterward. Main-process TypeScript build, renderer typecheck/production build, repository lint and whitespace checks passed. Earlier full-workspace results above remain the cross-package baseline. Follow-up code is original within the existing GPL application scope, with no new dependencies or incorporated third-party source.


## Editor presentation follow-up (2026-11-08)

Check the mode-dependent tab contract: Audio hides Score; Score hides Instrument, Automation and UDO; Both shows all tabs. Interface and Comments remain visible, hidden content remains authored, and a hidden active tab falls back to Interface. No inactive-content banner occupies editor space. Edit code appears only inside Score, Instrument and UDO and edits their existing shared lock. Score-source info opens contextual numeric/named-target help, with self/mixed-target examples in Both. Verify Close, backdrop and host-window Escape dismissal, focus restoration, event isolation and cleanup in docked and floated editors. This change reuses existing GPL application controls and the installed icon package; it adds no dependency or third-party source.

Validation: all 27 Machine editor regressions passed, including two-document help hosting, focus restoration, Close/backdrop/Escape dismissal, event isolation and unmount cleanup. Removing the portal isolation guard made its regression fail; restoring it returned the suite to green. The full app suite passed 5,930 tests with 15 skipped across 543 files. Renderer typechecking/production build, repository lint and `git diff --check` passed. This follow-up was verified through automated UI tests; no new native desktop interaction or listening pass was performed.


## Develop integration (2026-11-10)

Fetched `origin/develop` and fast-forwarded the worktree from `8c88872e` to `c5219239` (nine upstream commits), then reapplied all uncommitted Machine work. Resolved playback lifecycle, editor identity, patch imports, parameter-preservation and deleted-Sound-editor conflicts. The replacement Machine automation panel retains upstream history metadata propagation. The pre-merge recovery stash is `8dcf8373a7bda999988f80fefbeeb20660ac3e01`; feature changes remain uncommitted. No new third-party material or dependencies were incorporated.

Post-merge validation passed: 192 focused playback/Machine/BSB history tests; data build; main-process build; renderer typecheck and production build; full `pnpm test` (data 3,372 passed / 5 skipped, app 6,363 passed / 15 skipped across 550 files, CLI 24, engine client 47, Java tests, 14 native unit tests and 72 repository script checks); `pnpm lint`; and `git diff --check`. Workspace tests used the previously documented writable Maven cache and native engine path. Logs: `/private/tmp/machine-merge-workspace-tests.log`, `/private/tmp/machine-merge-focused.log`, `/private/tmp/machine-merge-lint.log` and `/private/tmp/machine-merge-renderer-build.log`. No new manual desktop, listening or native Windows/Linux acceptance was performed.


## Compact history verification (2026-11-10)

The Machine owner-only BSB preparation gap was fixed and documented in `specs/103-global-undo-redo/history-footprint-audit.md`.
All 32 BSB actions now cover canonical Machines with zero whole-project history-copy calls, bounded
retained records and undo/redo identity checks. Fifteen small edit families remain below 8 KiB with
large unrelated content; a small change to a long program retains text spans. One hundred grouped
control updates stay in one record with bounded endpoint hints and cancel back to the saved state.
Full workspace tests passed (app 6,412 passed / 15 skipped), alongside the main build, repository lint
and whitespace checks. These are deterministic retained-byte estimates and work counts; no heap,
wall-clock performance or additional desktop acceptance was measured.

### Review follow-up acceptance

The full workspace suite passed, including 6,800 app tests. The focused review suite passed 227 tests after the UDO layout adjustment. The app main, preload, and renderer builds, renderer type check, lint, and data API documentation checks passed.

At 100% zoom in the built macOS Electron application, a disposable project exercised Both → Audio → Both with Score tab restoration. The locked UDO list and toolbar remained reachable at the default docked editor height. In both the docked and detached editor windows, opening Automation Edit focused Cancel. Changing a draft checkbox and pressing Escape discarded the change, restored focus to Edit, and left the checkbox unchanged when reopened.

### Library and publishing acceptance

The existing local library upgrades from version 1 to version 2 on open. File-backed repository tests cover legacy Machine modes, nested metadata, import deduplication, repeat opens, and rollback with retry after an interrupted upgrade.

The Blue 3 client test publishes a canonical Both Machine and imports a new library item with the same XML and score targets. In `blue-site`, the isolated HTTP integration suite passed all 29 tests, including authenticated Machine publishing and anonymous download through the service. Both responses retained the canonical type and exact XML. The bundled manual rendered with the Machine, Live Space, library upgrade, and Blue Share documentation.

### Score testing and audition follow-up

Select a timeline Machine or Instance and use **Audition ScoreObjects** (Cmd/Ctrl+Shift+A) to hear it. In the Machine editor, use **Test** to inspect the generated score. The library draft editor also offers **Audition** for unsaved changes.

In the built macOS Electron app, the bundled Python example passed three consecutive Test runs. A disposable copy with a 5.25-second delay reproduced the previous Java transport timeout and returned generated notes with the new limit. The score-level Audition command started playback for the selected clip.

## Closeout (2026-12-01)

All 65 implementation and review tasks are complete. The gear beside Test opens Machine
Configuration in the editor’s host window. Apply commits one output change. Cancel and Escape
discard the choice. The final interaction was exercised in the docked and detached macOS Electron
editors. The manual describes what happens to content when an output mode hides its tabs.

The four renamed bundled examples are `score_machine.blue`, `score_machine_2.blue`,
`line_object_audio_machine.blue`, and `pvoc2_audio_machine.blue`. Each was verified to open with
the expected Machine mode. The historical source examples remain available for migration testing.

The acceptance evidence above covers migration, generation, editor and history behavior, Live Space,
library upgrades, and Blue Share. Manual Windows and Linux desktop checks and a separate listening
pass for shaped envelopes remain outside the recorded acceptance. The automated routing and
envelope regressions cover those behaviors at the model and engine boundaries.
