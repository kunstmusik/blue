# Project XML evidence

## Ownership and boundaries

The [reader](../../../rust/crates/blue-data/src/project/xml.rs) builds a short-lived tree with a 350,000-node parser limit. Depth above 64, an indexed path over 4,096 bytes or total indexed paths above 24 MiB fail validation. Only [typed fields](../../../rust/crates/blue-data/src/project/mod.rs) survive a successful read. The TypeScript reader uses its own Element utilities.

| Owner                                                                                | Operation                        | Result                                                                                                                                                                              |
| ------------------------------------------------------------------------------------ | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Native `ProjectDocument` or WASM `Project`                                           | Synchronous load                 | Success installs the candidate. Failure preserves prior state for inspection and saving but blocks compilation. Rust drops the document and JS releases its handle with `free()`.   |
| Host                                                                                 | Supply label and fresh ID prefix | Preserve existing parameter IDs. The default mixer uses zero-based indices for missing IDs. Omitted sections default to a disabled mixer, empty 1×8 Live grid and 12TET MIDI setup. |
| Document                                                                             | Clone or save                    | An independent copy retains authored IDs. Saved XML belongs to the caller. No filesystem or history operation occurs.                                                               |
| [Standalone resource reader](../../../rust/crates/blue-data/src/project/resource.rs) | Load a single item               | Success returns detached data. Failure returns diagnostics without a value. No whole library import or network access.                                                              |

See the [coverage matrix](../csd-generation/evidence.md#coverage-and-boundaries) for typed project sections and separate rendering limits. Unknown plugins and unsupported types fail validation.

## Compatibility and migration evidence

The reference for canonical output is [TypeScript Blue](../../../packages/blue-data/src/blue-data/xml-policy.ts) at `d88265794e336344e660acc28a00654d12b55b11`. The differential runner builds the current checkout. The Java behavioral reference is [BlueData.loadFromXML and saveAsXML](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/BlueData.java) at `3ca3f40579c48a023299a68130d8ab6b9e950974`. Java source is neither copied nor run by the parity harness.

| Owner and evidence                                                                                                                                                             | Applied contract                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Project upgrades](../../../specs/116-xml-compatibility-contracts/research.md#project-migrations), Java `UpgradeManager`, `ProjectUpgrader_2_1_10` and `ProjectUpgrader_2_3_0` | Treat missing version as old. Wrap a sole pre-2.3 root PolyObject in Score before resolving timing. Reject competing roots. Move inline state into Score and resolve legacy zoom and snap at the timing owner.                                                                                                                                   |
| Java `BlueData` and `Score`, root context `c8cd7970`, move to Score `98103a21`, sample rate move `dfa46c62`                                                                    | On the raw tree, move historical sample rate to project properties if absent. Warn on agreement (`P-CONTEXT-RATE`) or fail on conflict. Warn for redundant PPQ 960 (`P-PPQ`) and reject custom resolutions. Compare any two remaining contexts, keeping an equivalent Score context. Omit redundant fields on save.                              |
| Java `TimeContext` and `TempoMap` at `8365ffc4`, `MeterMap` at `aa15d3c8`, `TimeState` at `f26e9726`, `SoundObjectUtilities` and `GenericScore` at `c7b0d280`                  | Time and score loaders accept historical beat fields and score text aliases. Reject competing values. Compare standalone context rates with a 30 fps default before applying the Score display default of 24 fps, following TypeScript.                                                                                                          |
| Java `ProjectProperties`, `InstrumentAssignment` and `GenericInstrument.loadFromXML/saveAsXML` at the reference revision                                                       | Media-copy reader alias `copyToMediaFolderOnImport` saves as `copyToMediaFileOnImport`. Accept the TypeScript assignment aliases `id` and `enabled` and save `arrangementId` and `isEnabled`. No unresolved library references.                                                                                                                  |
| Java `Mixer` and `Parameter` at `bc180456`, `Channel` and `LiveData` at `ecd8d3dd`, `MidiInputProcessor` at `0e836e85`, `Scale` at `ecd90f7f`                                  | Follow TypeScript extensions for metering and four extra pan parameters alongside Volume. Support historical empty channel lists. When both Live command flags are missing in a present Live section, enable them on read. Missing Live sections use the normal defaults.                                                                        |
| `BlueData.java` (last change `dfa46c62`), `ProjectProperties.java`, `upgrades/ProjectUpgrader_2_1_10.java` (`eac21b98`)                                                        | Move matching historical 0dbfs assignments to realtime and disk properties before 2.1.10. Preserve other lines. Conflicting values or explicit disabling fail atomically.                                                                                                                                                                        |
| `Marker.java`, `MarkersList.java`, `midi/MidiInputProcessor.java` and the blue-clojure module's `ClojureProjectData.java`                                                      | Read marker times, MIDI scales and library dependencies as typed values. Conflicting historical and canonical marker forms fail. Significant whitespace in scratch and source fields survives the writer.                                                                                                                                        |
| `Arrangement.java`, `SoundObjectLibrary.java` (`afaab1f3`), `soundObject/PolyObject.java` and `LiveData.java` (`ecd8d3dd`)                                                     | Resolve historical assignment references to independent instrument copies. Preserve explicit object IDs. For a missing ID, map its original index to a new free library ID and update nested references. Reject conflicting indices, unresolved instances and cycles. Preserve stale Live set references with a warning, including after reload. |
| `udo/UserDefinedOpcode.java` (`46cc5f74`), `udo/OpcodeList.java`, `orchestra/BlueSynthBuilder.java` and `mixer/Effect.java`                                                    | Parse legacy project declarations before canonical save. Class-local signatures and old parameter-list names use the same readers for project, disk, library and BlueShare XML. Empty opposing UDO fields warn and normalize. Nonempty conflicts fail. Modern output signatures follow the current TypeScript formatter.                         |

Java class paths are relative to `blue-core/src/main/java/blue/` unless otherwise indicated. Revisions identify source changes. [Disk, library and BlueShare entry points](../../../specs/116-xml-compatibility-contracts/research.md#standalone-disk-and-blueshare-paths) load resources independently in Java. Keep class-local rules in the resource readers, independent of project version.

## Verification and provenance

The [native tests](../../../rust/crates/blue-data/tests/project.rs) and [differential fixtures](../../../rust/parity/project-suite.mjs) use the [GPL sine project](../../../skills/blue-projects/assets/example.blue) in place. Compare sparse and complete saves, a missing Pan ID, isolated loads, edits and reversals, CDATA, character references, whitespace and Unicode. With the reference at Blue `6836632ac`, the native, Node WASM and Chromium WASM comparisons covered the following cases.

- 256 project XML cases cover 155 successful round trips and 101 rejections, including intentionally unsupported inputs. Successful cases compare full canonical XML before and after an edit, undo, redo, reload and TypeScript cross-reading. Shared rejection cases compare structured diagnostics apart from XML parser wording. Rust-specific rejections must preserve prior state.
- 78 standalone item cases cover 39 successes and 39 failures across three origins. Compare complete XML and standalone opcode text when applicable.

The repository GPL-3.0-or-later scope retains the [MIT notice](../../../rust/LICENSE-blue-data-MIT) for TypeScript adaptations including 12TET numeric defaults. See the [dependency inventory](../../../rust/README.md#provenance) and [lockfile](../../../rust/Cargo.lock) for [roxmltree 0.21.3](https://crates.io/crates/roxmltree/0.21.3) under MIT, ego-tree attribution under ISC and ryu-js under Boost 1.0. The libraries include no example XML.

## Historical imports

The [migration fixtures](../../../rust/parity/historical.mjs) and [native tests](../../../rust/crates/blue-data/tests/historical_timing.rs) compare the live TypeScript loader, canonical writer, warning source paths, clock, CSD and atomic failure. References below use Java `3ca3f40579c48a023299a68130d8ab6b9e950974` and the earlier revisions identified in [the compatibility research](../../../specs/116-xml-compatibility-contracts/research.md). These are original Rust implementations within the existing license scope. The examples stay in their respective trees.

- [ProjectUpgrader_2_3_0](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/upgrades/ProjectUpgrader_2_3_0.java), `score/Score` and `TempoMap` establish placement and linear tempo conversion. Index paths before moving root fields into Score. Validate version 1 normalized coordinates against the line bounds and version 2 absolute coordinates directly. Retain enabled and visible flags, points and curves. Validate pairs supplied as attributes or children. Equivalent maps coalesce. Competing sources, invalid BPM and repeated or unordered positions fail. The empty map uses TypeScript's constant 60 BPM default. Java writes a linear default with the same single-point timing.
- Java `c0e1a1a2f` introduced nested TimeState. `949dfce` retired the ruler interval. The [shared timing loader](../../../rust/crates/blue-data/src/project/timing/historical.rs) handles project and standalone PolyObjects. Inline state and a competing nested state fail. Convert `pixelSecond` to timeline zoom iterations and numeric snap to the nearest enum. A legacy zero snap warns and maps to SIXTY_FOURTH. Retain positive Java integer `timeUnit` values through copy and save. Reopen warns again because the ruler is inactive. PianoRoll retains its own interval, warns with `SL-H06` and requires positive numeric snap. Java ignores the retired PianoRoll interval. No field changes application zoom.
- Java `soundObject/PolyObject` reads the old shared height as `max(index - 1, 0)`. Version 2 is already zero-based. Require agreement with supplied default and per-layer indices and keep any custom heights. The [property reader](../../../rust/crates/blue-data/src/project/properties.rs) recognizes only the complete inactive `CSLADSPASettings` default from the writer before Java `8d2b7c5`. Warn with `PP-LADSPA-RETIRED-DEFAULT` and omit it on save. Active or populated settings fail.
- `BSBGraphicInterface` reconstructs its naming helper from loaded widget names. The exact empty `uniqueNameManager` with `defaultPrefix="bsbObj"` and Java integer index at least −1 is a bounded TypeScript convention. Warn with `R-BSB-UNIQUE-NAME-STATE` and omit it. Java `BSBLabel` and `SwingHTMLFontParser` and TypeScript `legacy-swing-html.ts` inform [legacy label text and font conversion](../../../rust/crates/blue-data/src/project/bsb/widget/label.rs). The ReverbSC and Freeverbw labels recover Roboto bold at sizes 18 and 36. Version 2 preserves literal text. Competing markup and explicit legacy font data fail safely.
- Java `BSBObject` omitted widget IDs. `Preset` and `LiveObject` constructors generated missing IDs. The portable readers reserve authored IDs before allocating deterministic IDs per interface, preset tree or Live grid. Stale Live references cannot bind to a generated ID. Unresolved preset selections fail. Rust rejects blank or duplicate authored IDs even where TypeScript can repair them. The [identity tests](../../../rust/crates/blue-data/tests/historical_ids.rs) and [widget tests](../../../rust/crates/blue-data/tests/bsb_legacy.rs) cover collision and copy behavior.

## Reader limits

The old 100,000-node ceiling excluded both large projects. Counts include whitespace and text nodes. On macOS arm64 the [native inventory driver](../../../rust/crates/blue-data/examples/corpus.rs) used a debug build and `/usr/bin/time -l`. Each Node run created one release WASM handle, loaded the input, saved on success and sampled `process.resourceUsage().maxRSS`. The figures below are whole-process peak MiB, rounded, without subtracting host startup. Native runs also check copy and reload on success.

| Input                                 |   Nodes | Native before → after | Node before → after | After                     |
| ------------------------------------- | ------: | --------------------: | ------------------: | ------------------------- |
| syzygyr.blue                          | 310,194 |               19 → 98 |            88 → 147 | TrackerObject unsupported |
| syzygyr canonical                     | 315,771 |               18 → 97 |            87 → 146 | TrackerObject unsupported |
| tapePiece.blue                        | 111,162 |               14 → 82 |            84 → 109 | Accepted                  |
| tapePiece canonical                   | 165,878 |               16 → 81 |            85 → 124 | Accepted                  |
| 200,000 empty siblings under blueData | 200,002 |               11 → 53 |            72 → 104 | Unknown member rejected   |

The new ceiling includes all four input forms. The independent path budget limits amplification from repeatedly copying a long ancestor name. [Limit tests](../../../rust/crates/blue-data/tests/xml_limits.rs) exceed each of the node, aggregate path and nesting limits separately and verify atomic failure. These measurements apply only to the sampled inputs. Total process memory depends on the project and host.

## Bundled project inventory

On December 17, 2026, [the inventory](../../../rust/parity/corpus.mjs) scanned 67 paths each in `examples/` and `packages/blue-app/assets/examples/`. SHA-256 deduplication yields 77 distinct byte sequences. TypeScript accepted all 77, with stable saves, reloads and history copies. Native Rust and Node WASM agreed on load reports and canonical saves. The scanner checks source bytes after every read and never executes embedded code or plays examples.

| Probe                    | Before, distinct | After, distinct | Before, paths | After, paths |
| ------------------------ | ---------------: | --------------: | ------------: | -----------: |
| Original XML             |           0 / 77 |     **34 / 77** |       0 / 134 | **60 / 134** |
| TypeScript canonical XML |           1 / 77 |         36 / 77 |       1 / 134 |     62 / 134 |

Before migration the first failures were 84 root tempo, 36 score tempo, 10 inline pixelSecond and four parser-limit failures by path. Each newly accepted original now requires a stable Rust copy, save and reopen, and a byte-identical TypeScript re-save. Two independent TypeScript imports identify only newly allocated ID attributes during comparison. Authored IDs and all other XML remain exact. Canonical input must re-save byte for byte. `examples/soundObjects/objectBuilder.blue` and `packages/blue-app/assets/examples/soundObjects/score_machine.blue` pass only as converted input. The separate [CSD suite](../csd-generation/evidence.md#verification) uses trusted fixtures.

### Accepted originals

Each tree opens the following 30 files. Names below omit the `.blue` extension. Four Dave Seidel files have different source bytes in the two trees.

| Directory                                          | Projects                                                                                                                                                                                |
| -------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| features                                           | mixer, soundObjectLibrary_twelveTone                                                                                                                                                    |
| pieces/brianWong                                   | FMbot-00, Falltan, Pythongorean Wanderers                                                                                                                                               |
| pieces/daveSeidel                                  | GeminiNebula, TimewaveCanon, Owllight, Palimpsest, Aurora, UnstillLight, Gyre                                                                                                           |
| pieces/daveSeidel, different versions in each tree | centaur-pelog_cloud_study, meta-slendro_cloud_study_1, meta-slendro_cloud_study_2, DriftStudyIII                                                                                        |
| pieces/stevenYi                                    | onTheSensationsOfTone_final                                                                                                                                                             |
| scripting                                          | mikelsonPmask                                                                                                                                                                           |
| soundObjects                                       | external_AthenaCL1, external_AthenaCL2, external_AthenaCL3, external_AthenaCL4, external_commonMusic, external_commonMusic3, external_ngen1a, external_ngen1b, patternObject, pianoRoll |
| techniques                                         | tapePiece, twelveTone                                                                                                                                                                   |

### First remaining blockers

| Original XML                                      | Distinct | Paths |
| ------------------------------------------------- | -------: | ----: |
| LineObject, ObjectBuilder, TrackerObject or Sound |       18 |    24 |
| BSB dropdown or subchannel dropdown               |       14 |    28 |
| Tuning, Python or Switch processor                |        6 |    12 |
| Sound layer automation                            |        4 |     8 |
| Empty arrangement                                 |        1 |     2 |

The canonical probe also exposes BSBLineObject and BSBFileSelector. Each result describes only the first blocker. Existing [score fixtures](../../../rust/parity/score4.mjs) and [instrument fixtures](../../../rust/parity/project4.mjs) keep these unsupported cases closed. Review their Java loader, writer and execution behavior before extending support.

Run `pnpm rust:corpus` or add `--out <new-file.json>` for per-file diagnostics. The [reviewed exceptions](../../../rust/parity/corpus-baseline.json) bind each probe to its expected issue code, type or member and original indexed path. Remove resolved entries. New inputs and regressions on previously accepted files fail the inventory.

### Compatibility beyond the first diagnostic

On December 18, 2026, `pnpm rust:corpus` reproduced the Phase 6 baseline in native Rust and Node WASM. A separate read-only scan of the 77 original documents found multiple known gaps in 16 of the 43 rejected documents. Each row below counts a document once per family, regardless of which diagnostic appears first. These counts guide implementation order. They cannot predict the number of new successful imports.

| Family             | Original XML markers                                               | Contain family | Only flagged family |
| ------------------ | ------------------------------------------------------------------ | -------------: | ------------------: |
| Blue Synth Builder | BSBDropdown, BSBSubChannelDropdown, BSBLineObject, BSBFileSelector |             24 |                  14 |
| Sound objects      | LineObject, ObjectBuilder, TrackerObject, Sound                    |             18 |                   8 |
| Processors         | TuningProcessor, PythonProcessor, SwitchProcessor                  |              7 |                   2 |
| Layer automation   | parameterId under soundLayer                                       |              7 |                   2 |
| Arrangement        | No instrumentAssignment under arrangement                          |              5 |                   1 |

Start with the dropdowns and sound objects. Recheck the originals after each extension and investigate newly exposed diagnostics. Preserve strict rejection until each form has a typed model and documented Java read/write behavior.

The first milestone is stable import, history copy, save, reopen and TypeScript cross-read for all 77 originals without conversion. Broader compatibility also needs independent projects and historical resources, [CSD and offline audio comparisons](../csd-generation/evidence.md), [opt-in host behavior](../host-execution/evidence.md) and [editing and undo checks](../project-editing/evidence.md) for each supported family. Never run embedded code during the read-only inventory.
