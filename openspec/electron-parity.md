# Electron parity inventory

Use this inventory to see which parts of an Electron workflow a composer can use in Rust, what has been tested and what to try next. The [roadmap](roadmap.md#next-rounds-toward-electron-parity) sets the order. The initial comparison uses the committed Electron and Rust sources through `15517fc55` (Phase 79). In-progress changes stay open until their evidence lands.

Start with [composing from scratch](#cumulative-desktop-acceptance), [Window panels](#window-panels), [File and Edit](#files-history-and-imports), [Score creation](#score-creation-matrix), [score editing](#score-editing-and-media), [instruments](#orchestra-udos-and-libraries), [mixer](#mixer-and-automation), [playback](#playback-and-export) or [tools](#settings-tools-and-platforms).

- **Checked** means a linked test or comparison passed for the named case. **Partial** means the existing path covers a subset or differs from Electron. **Open** means a known gap at this baseline. **?** means unverified. **—** means inapplicable.
- **Load/save** covers preserving project or resource data. **Create** means a user can add the item through the indicated desktop entry point. **Edit** covers changes to existing content. **Play/render** tracks sound or execution, with compiler-only work identified separately. **UI/keys** includes layout, focus, menus and shortcuts. A target phase is provisional. Deferred items remain visible.
- At phase review, check the Electron entry point again, update only the affected cells and link the specific [capability evidence](specs/) with revision, inputs, result and remaining limits. Add new commands here when the menus or editors change. For UI claims, compare matched captures and exercise keyboard dispatch. For sound claims, record the engine run. Keep unsupported and untested cases distinct.

The [XML inventory](specs/project-xml/evidence.md#bundled-project-inventory) accepted 77 distinct bundled projects across 134 paths. The separate [host-free generation check](specs/csd-generation/evidence.md#bundled-project-generation) pins 27 successful originals and the first diagnostic for each of 50 others. Neither count measures desktop workflow coverage.

## Cumulative desktop acceptance

**Open.** Use one new editable project, with no imported study or hand-edited XML. Use a disposable project path. Record the Electron and GPUI steps, app revisions, display settings, engine version and output checks in [desktop evidence](specs/desktop-workbench/evidence.md). Earlier tests of individual steps are useful starting points.

| Step       | What to demonstrate in the app                                                                                                                       | Current evidence and next check                                                                                                                                                         |
| ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1. Start   | From Welcome choose New Project. Add a GenericInstrument with a recognizable sound.                                                                  | [Welcome](specs/desktop-workbench/evidence.md#welcome-screen) and [arrangement]. The starter already contains music. Mute or remove it so the test can only hear newly authored events. |
| 2. Build   | Create and reorder groups and layers. Add a PianoRoll, PatternObject and nested PolyObject directly. Enter two distinct pitches and a short pattern. | 81.5. Verify layer order, nesting and the intended instrument on each placement. Check an empty project separately.                                                                     |
| 3. Revise  | Change a note and a layer, undo and redo each, then add tempo and meter changes.                                                                     | 81.5 and before 92. Check stable targets, dirty state and the beat-to-time conversion across both boundaries.                                                                           |
| 4. Persist | Save, edit, undo to clean, close and reopen. Inspect the same score, assignments, maps and generated events.                                         | [Project files](specs/desktop-workbench/evidence.md#phase-11-project-files). Check musical content after reload and history within the original session.                                |
| 5. Hear    | Play the passage, stop and replay. Render to Disk from the app.                                                                                      | [Project Play] covers part. Check timing, pitches, silence outside the intended passages, WAV duration and channels. Cancel a second render without damaging the first output.          |

## Window panels

The [Electron Window registry](../packages/blue-app/src/shared/workbench-menu.ts) and [panel dispatcher](../packages/blue-app/src/renderer/components/workbench/WorkbenchPanelContent.tsx) define these 26 entries. Compare [GPUI panel identities](../apps/blue-gpui/src/workbench/registry.rs), [panel construction](../apps/blue-gpui/src/workbench.rs) and the [shortcut plan](roadmap.md#workbench-windows-before-orchestra). Seven identifiers match at the baseline. GPUI also has Generated CSD, Source, Project details and Syntax. A matching title or related tab alone leaves the workflow unverified.

Electron initially opens Score, Project Properties, Mixer and Output. Check a fresh layout separately from a restored one. For every new entry, verify reveal, refocus without duplication, close/reopen, float, shortcut dispatch from an editor and isolation between projects.

### Editors

| Electron panel       | Load/save | Create  | Edit    | Play/render | UI/keys | Evidence and next check                                                                                                                                                            |
| -------------------- | --------- | ------- | ------- | ----------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Score]              | Partial   | Partial | Partial | Partial     | Partial | [Selection]. Start with 81.5 and the [creation matrix](#score-creation-matrix).                                                                                                    |
| [Orchestra]          | Partial   | Partial | Partial | Partial     | Partial | [Arrangement]. Extend creation and replacement in 87–90.                                                                                                                           |
| [Global Orchestra]   | Partial   | —       | Open    | Partial     | Open    | [Global code](specs/csd-generation/evidence.md#coverage-and-boundaries). In 91 edit project code independently of instrument globals.                                              |
| [Global Score]       | Partial   | —       | Open    | Partial     | Open    | [Project fields](../rust/parity/project4.mjs). In 91 check event timing and persistence.                                                                                           |
| [Tables]             | Partial   | —       | Open    | Partial     | Open    | [Table allocation](specs/csd-generation/evidence.md#ownership-and-transitions). In 91 check authored tables and number conflicts.                                                  |
| [UDOs]               | Checked   | Checked | Partial | Partial     | Partial | [Definitions] and [preview]. [UDO exchange and completion](specs/desktop-workbench/evidence.md#phase-81-udo-exchange-and-completion). Library connections in 85.                   |
| [Project Properties] | Partial   | —       | Partial | Partial     | Partial | [Project details](../apps/blue-gpui/README.md#preview-and-edit-blue-projects) on Cmd/Ctrl+7 supports title edits. In 91 cover information, realtime, disk, media and Clojure tabs. |
| [Blue Live]          | Partial   | Open    | Open    | Open        | Open    | [Live XML] and [compiled plans](specs/csd-generation/evidence.md#verification). In 104 exercise trigger, release and shared audio.                                                 |
| [Clips]              | Partial   | Open    | Open    | Open        | Open    | [Clip model](../rust/crates/blue-data/src/project/clips.rs). In 96–99 author bins, slots and scenes, transfer both ways, launch and hand off to Score.                             |

### Properties

| Electron panel            | Load/save | Create  | Edit    | Play/render | UI/keys | Evidence and next check                                                                                                       |
| ------------------------- | --------- | ------- | ------- | ----------- | ------- | ----------------------------------------------------------------------------------------------------------------------------- |
| [Scratch Pad]             | Partial   | —       | Open    | —           | Open    | [Text preservation]. After core authoring, check F5, whitespace, undo and reopen.                                             |
| [Score Object Properties] | Partial   | —       | Partial | Partial     | Partial | [Inspector]. Extend beyond the four editable families and check nested selection.                                             |
| [Libraries]               | Open      | Open    | Open    | ?           | Open    | 82–86. Prove user database compatibility, scope, editors, preview, transfer and recovery.                                     |
| [Project SoundObjects]    | Partial   | Open    | Open    | Partial     | Open    | [Reference resolution]. In 83–85 check F4 and linked copies separately from Libraries.                                        |
| [Audio File Player]       | —         | —       | —       | Open        | Open    | Media follow-up. Verify file selection, seek, stop, device release and the unresolved Java F6 binding.                        |
| [SoundFont Viewer]        | ?         | —       | —       | ?           | Open    | Deferred tools review. Check banks, presets and unsupported files.                                                            |
| [Markers]                 | Partial   | Partial | Partial | —           | Open    | [Ruler edits]. After core authoring check the separate list, Shift+F4 and navigation.                                         |
| [Undo History]            | —         | —       | —       | —           | Open    | [History] exists. Verify the panel, labels, current position and branching after undo.                                        |
| [MIDI Input]              | Partial   | —       | Open    | Open        | Open    | [MIDI mappings](../rust/parity/project4.mjs) exist in the project. Before 104 test permission denial, disconnect and release. |

### Output and REPL

| Electron panel        | Load/save | Create  | Edit    | Play/render | UI/keys | Evidence and next check                                                                  |
| --------------------- | --------- | ------- | ------- | ----------- | ------- | ---------------------------------------------------------------------------------------- |
| [Score Object Editor] | Partial   | —       | Partial | Partial     | Partial | [Docked editor]. Verify each [editor family], Test and audition separately.              |
| [Mixer]               | Partial   | Partial | Partial | Partial     | Partial | [Channel strips]. Check startup visibility and [live operations](#mixer-and-automation). |
| [File Manager]        | ?         | ?       | ?       | ?           | Open    | Deferred tools review. Check paths, file actions and transfers into a project.           |
| [Virtual Keyboard]    | —         | —       | —       | Open        | Open    | Before 104 verify focus loss, note release and device changes.                           |
| [Output]              | —         | —       | —       | Partial     | Partial | [Engine diagnostics]. Compare output actions, focus and stale output on stop/replay.     |
| [JavaScript Console]  | —         | —       | —       | Open        | Open    | Deferred REPL review. Check session scope and interpreter reset.                         |
| [Python Console]      | —         | —       | —       | Open        | Open    | Deferred REPL review. Check Jython state, output and reset separately.                   |
| [Clojure REPL]        | —         | —       | —       | Open        | Open    | Deferred REPL review. Verify classpath, dependencies and shutdown.                       |

## Files, history and imports

Compare the [Electron application menu](../packages/blue-app/src/main/application-menu.ts) and [handlers](../packages/blue-app/src/main/main.ts) with [GPUI File](../apps/blue-gpui/src/workbench/files.rs), [menus](../apps/blue-gpui/src/menus.rs) and [key bindings](../apps/blue-gpui/src/main.rs). Cmd on macOS corresponds to Ctrl elsewhere unless a command specifies another binding.

| Electron entry                                                                     | Status  | Evidence and next check                                                                                                                                                                                                                            |
| ---------------------------------------------------------------------------------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Welcome] and File → New Project, Open Project                                     | Partial | [Welcome](specs/desktop-workbench/evidence.md#welcome-screen) and [project files](specs/desktop-workbench/evidence.md#phase-11-project-files). Cmd/Ctrl+N and O exist. In 81.5 compare absent and explicitly empty Score and arrangement sections. |
| Recent Projects                                                                    | Partial | [Recent files] appear on Welcome. Check the File submenu, No Recent Projects, stale paths, removal and concurrent windows.                                                                                                                         |
| [Open Example Project](../packages/blue-app/src/main/open-example-project-flow.ts) | Open    | Before 92 verify bundled examples, safe copies and resolved assets. Keep originals unchanged.                                                                                                                                                      |
| Close Project and Quit Blue                                                        | Partial | [Project sessions]. Compare Shift+Cmd/Ctrl+W with GPUI Close Window on Cmd/Ctrl+W, including floating frames, unsaved drafts, Cancel and quit.                                                                                                     |
| Revert                                                                             | Open    | Before 92 test external edits, unsaved changes, cancelled replacement, history and playback invalidation.                                                                                                                                          |
| Save and Save as…                                                                  | Partial | [Save checks](specs/desktop-workbench/evidence.md#phase-11-project-files). Recheck picker cancellation, existing destinations, external conflicts, path changes, media and script grants on each platform.                                         |
| Import CSD File                                                                    | Open    | Before 92 import into a project and check instruments, score, options and undo. Opening [standalone CSD](../apps/blue-gpui/README.md#edit-csound-text) uses a separate buffer.                                                                     |
| Import from ORC/SCO                                                                | Open    | Before 92 verify paired file selection, missing counterpart, encoding and atomic failure.                                                                                                                                                          |
| [Import MIDI File]                                                                 | Open    | Before 92 compare [track mapping](../packages/blue-app/src/main/midi-import-service.ts), tempo, instrument IDs, cancellation, save and reopen.                                                                                                     |
| Undo and Redo                                                                      | Partial | [Typed history]. GPUI binds project undo to Cmd/Ctrl+Alt+Z separately from text undo. Check focus, action labels and both Windows redo bindings.                                                                                                   |
| Cut, Copy, Paste and Select All                                                    | Partial | [Selection](specs/project-editing/evidence.md#phase-22-group-edits) and [note clipboard]. Verify text, object and library destinations from detached editors in 81 and 85.                                                                         |

## Score creation matrix

The [Electron Add SoundObject menu](../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx) offers fourteen choices. The [GPUI menu](../apps/blue-gpui/src/workbench/timeline/structure.rs) and [structural operation](../rust/crates/blue-data/src/project/score/structure.rs) expose direct creation of GenericScore at this baseline. Pasting a resource or opening a fixture exercises a different path. Compare the [Rust object reader](../rust/crates/blue-data/src/project/score.rs), [score fixtures](../rust/parity/score4.mjs) and [editor dispatcher](../packages/blue-app/src/renderer/components/workbench/panels/score-object/editor-registry.tsx) when extending this matrix.

| Choice             | Load/save | Create  | Edit    | Play/render | UI/keys | Evidence and next check                                                                                                                                                                            |
| ------------------ | --------- | ------- | ------- | ----------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [GenericScore]     | Checked   | Checked | Partial | Checked     | Partial | [Create and remove], [rendered edit](specs/csd-generation/evidence.md#verification). In 81.5 check creation on new layers.                                                                         |
| [PianoRoll]        | Checked   | Open    | Partial | Partial     | Partial | [Notes], [timing], [scheduled move]. In 81.5 create, edit, reopen and play. Track [local zoom](roadmap.md#piano-roll-follow-ups) separately.                                                       |
| [PatternObject]    | Checked   | Open    | Partial | Partial     | Partial | [Grid] and [rows]. In 81.5 create and verify pattern events.                                                                                                                                       |
| [PolyObject]       | Partial   | Open    | Partial | Partial     | Partial | [Nested targets]. In 81.5 add inside a group and verify parent, child position and back navigation.                                                                                                |
| [AudioFile]        | Partial   | Open    | ?       | Partial     | ?       | [WAV subset]. Before scheduled media verify file choice, duration and relinking.                                                                                                                   |
| Comment            | Partial   | Open    | ?       | —           | ?       | [Comment fixture](../rust/parity/score4.mjs). After 81.5 check multi-line text, whitespace and silence.                                                                                            |
| [External]         | Partial   | Open    | Open    | Open        | Open    | [Retained commands](specs/csd-generation/evidence.md#bundled-project-generation). After 81.5 check text and syntax. External execution requires separate host review.                              |
| [JMask]            | Partial   | Open    | Open    | ?           | Open    | [Generator subset](specs/csd-generation/evidence.md#coverage-and-boundaries) covers constants and seeded uniform random values. After 81.5 test editor families and generated events.              |
| [LineObject]       | Partial   | Open    | Open    | Partial     | Open    | [Line generation](specs/csd-generation/evidence.md#portable-score-generation). After 81.5 check curve editing, clipped playback and table allocation.                                              |
| [Machine]          | Partial   | Open    | Open    | Partial     | Open    | [Machine automation](specs/csd-generation/evidence.md#private-machine-automation). Cover score/audio modes, private controls and library migration in 82.                                          |
| [PythonObject]     | Partial   | Open    | Open    | Partial     | Open    | [Opt-in Java](specs/host-execution/evidence.md#java-execution). After 81.5 compare on-load and generation, grant denial and editing without execution.                                             |
| [JavaScriptObject] | Partial   | Open    | Open    | Open        | Open    | [Host tests](specs/host-execution/evidence.md#phase-5-verification) cover JavaScript outside GPUI. Track desktop execution separately from the editor.                                             |
| [TrackerObject]    | Partial   | Open    | Open    | Partial     | Open    | [Historical grids](specs/project-xml/evidence.md#phase-7-readers-and-writers) and [audio](specs/csd-generation/evidence.md#verification). After 81.5 verify ties, OFF rows, columns and templates. |
| [ZakLineObject]    | Open      | Open    | Open    | Open        | Open    | [Electron type](../packages/blue-data/src/sound-objects/zak-line-object.ts) lacks a Rust reader branch. Start with a standalone and project round trip before editor work.                         |

## Score editing and media

| Electron entry                                                                                              | Status  | Evidence and next check                                                                                                                                                                                                        |
| ----------------------------------------------------------------------------------------------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Score Manager]                                                                                             | Open    | [Layer controls](specs/project-editing/evidence.md#phase-21-layer-controls) cover existing rows. In 81.5 add, remove and reorder layers and groups, protect referenced contents and prove undo.                                |
| [Score settings], [rulers] and snap                                                                         | Partial | [Ruler display](specs/desktop-workbench/evidence.md#project-time-rulers) and [snap]. Check project ruler configuration separately from local piano roll settings.                                                              |
| [Edit Tempo Map] and [tempo line]                                                                           | Open    | [Timing](specs/musical-time/evidence.md) and [ramp rendering](specs/csd-generation/evidence.md#verification) cover existing data. Before 92 create, move, delete and undo points, then compare performed time.                 |
| [Edit Time Signature Map]                                                                                   | Open    | Before 92 edit meter boundaries and verify bar numbers, snapping and saved values across a change.                                                                                                                             |
| [Selection and object menu]                                                                                 | Partial | [Move and resize](specs/project-editing/evidence.md#phase-19-move-and-resize), [groups](specs/project-editing/evidence.md#phase-22-group-edits) and [properties]. Check duplicate, remove, object and layer colors per family. |
| Shift, Reverse, Follow the Leader, Align and Set Subjective Time to Objective Time                          | ?       | After 81.5 check selection order, mixed durations, rejection, one undo and score bounds.                                                                                                                                       |
| Convert to PolyObject or Machine, replace from buffer, Paste as PolyObject, Paste BSB As Machine and Export | ?       | With 85–86 check nested identity, links, independent copies, invalid destinations and disk round trips.                                                                                                                        |
| [Pattern layers] and [Tracks]                                                                               | Partial | [Pattern sources](../rust/parity/score4.mjs) and [Track gates]. Verify the two group editors independently of PatternObject.                                                                                                   |
| [Note processors]                                                                                           | Partial | [Generation subset](specs/csd-generation/evidence.md#bundled-project-generation). After 81.5 exercise chain order, parameters, nested scope, unavailable hosts, undo and actual events.                                        |
| [Piano roll settings]                                                                                       | Partial | [Scales], [field definitions] and [templates]. Check imported scales, overridden templates and zoom after creating a roll.                                                                                                     |
| [ClojureObject]                                                                                             | Partial | [Java execution](specs/host-execution/evidence.md#java-execution). Test existing documents, dependencies, draft retention and opt-in playback. This editor is outside the fourteen choices.                                    |
| [Sound automation]                                                                                          | Partial | [Private controls](specs/csd-generation/evidence.md#private-machine-automation). Compare Machine envelope editing separately from Score layer automation.                                                                      |
| [Missing Audio Assets]                                                                                      | Partial | [Rooted media access] diagnoses missing files. Before scheduled media test search, relink, cancellation and Save As.                                                                                                           |
| [AudioClip], [waveform] and [stretch](../packages/blue-app/src/main/clip-stretch-preparation.ts)            | Partial | [Track audio](../apps/blue-gpui/README.md#use-local-track-audio). Before scheduled media in 92–95 verify trim, fit, fades, tempo sync, looping, undo and unchanged source files.                                               |
| [Freeze/Unfreeze ScoreObjects](../packages/blue-app/src/main/freeze-score-objects.ts)                       | Open    | After qualifying disk rendering, check [frozen originals] in XML first. The baseline Rust reader lacks this type. Verify cancellation, failed output, restoration and undo.                                                    |

## Orchestra, UDOs and libraries

| Electron entry                                                                                                                      | Load/save | Create  | Edit    | Play/render | UI/keys | Evidence and next check                                                                                                                                                                                                                                                                                           |
| ----------------------------------------------------------------------------------------------------------------------------------- | --------- | ------- | ------- | ----------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Arrangement](../packages/blue-app/src/renderer/components/workbench/panels/orchestra/ArrangementPanel.tsx) and [GenericInstrument] | Checked   | Checked | Partial | Checked     | Partial | [Row operations and render]. In 88 verify replace, cut and transfer with Track, mixer and automation references.                                                                                                                                                                                                  |
| [BlueSynthBuilder]                                                                                                                  | Partial   | Open    | Partial | Partial     | Partial | [Instrument drafts] and [controls]. In 87 create and convert while preserving references.                                                                                                                                                                                                                         |
| [BSB designer] and [presets]                                                                                                        | Partial   | Partial | Partial | Partial     | Partial | [Design mode], [selection](specs/desktop-workbench/evidence.md#phase-50-bsb-selection-tools) and [presets](specs/desktop-workbench/evidence.md#phase-51-bsb-preset-management). Recheck child minimum sizes, padding, font metrics, bank counts, dropdown items and lines.                                        |
| [BlueX7]                                                                                                                            | Partial   | Open    | Open    | Partial     | Open    | [Controls](specs/project-xml/evidence.md#phase-66-track-instruments-and-bluex7) and [offline audio](specs/csd-generation/evidence.md#verification). In 89 check [SysEx import](../packages/blue-app/src/main/blue-x7-sysex-import.ts) and invalid banks.                                                          |
| [PythonInstrument]                                                                                                                  | Partial   | Open    | Open    | Partial     | Open    | [Java helper](specs/host-execution/evidence.md#java-execution). In 90 test preview, cancellation and scoped execution.                                                                                                                                                                                            |
| [JavaScriptInstrument]                                                                                                              | Partial   | Open    | Open    | Open        | Open    | [Host fixture](specs/host-execution/evidence.md#phase-5-verification). In 90 separate source editing from desktop runtime support.                                                                                                                                                                                |
| [UDO workspace]                                                                                                                     | Checked   | Checked | Partial | Partial     | Partial | [Style and Test Opcode] preview source. [UDO exchange and completion](specs/desktop-workbench/evidence.md#phase-81-udo-exchange-and-completion) covers file exchange, clipboard and overloads. Library transfers in 85.                                                                                           |
| [Embedded instrument UDOs]                                                                                                          | Checked   | Partial | Partial | Checked     | Partial | [Owner checks](specs/project-editing/evidence.md#phase-79-instrument-opcode-editing) and [offline render](specs/desktop-workbench/evidence.md#phase-79-instrument-opcode-editing) cover Generic and BSB. [UDO exchange and completion](specs/desktop-workbench/evidence.md#phase-81-udo-exchange-and-completion). |
| [Project effect definition]                                                                                                         | Partial   | Checked | Partial | Partial     | Partial | [New effects] and [definition editing]. Check library exchange and independence in 85–86.                                                                                                                                                                                                                         |
| [Embedded effect UDOs]                                                                                                              | Checked   | Checked | Checked | Checked     | Partial | [Effect drafts] and [staged edits and offline render](specs/desktop-workbench/evidence.md#phase-80-effect-opcode-editing). [UDO exchange and completion](specs/desktop-workbench/evidence.md#phase-81-udo-exchange-and-completion).                                                                               |

### Library boundaries

| Electron entry                                                        | Status  | Evidence and next check                                                                                                                                                                                |
| --------------------------------------------------------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [User library storage](../packages/blue-app/src/main/unified-library) | Open    | In 82 open disposable copies of the same Electron SQLite database from both apps. Verify migration once, conflicts, newer schemas, recovery and preservation of originals.                             |
| [Library editors] and Tools → Effects Library                         | Open    | In 83–84 check navigation, search, preview and independent drafts for instruments, UDOs, effects and SoundObjects. The [Tools handler](../packages/blue-app/src/main/main.ts) targets Libraries.       |
| [Project SoundObjects and Instances]                                  | Partial | [Nested references](../rust/parity/score4.mjs) resolve in projects. In 83–85 edit a shared definition, verify linked Instances change, independent copies stay fixed and deletion respects dependents. |
| [Score transfers], import and export                                  | Open    | In 85–86 test drag, copy, cut, paste, dependency remapping and failure rollback across scopes. Check project undo separately from user storage.                                                        |
| [Blue Share]                                                          | Open    | [Standalone XML](../rust/parity/resources.mjs) covers individual resources. In 103 use isolated cases for browsing, account state, preview, attribution, import and explicit publication.              |

## Mixer and automation

| Electron entry                                                                                                                                                                                                                                   | Status  | Evidence and next check                                                                                                                                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Channel strips](../packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx), groups and linked Tracks                                                                                                                 | Partial | [Gates], [levels](specs/desktop-workbench/evidence.md#phase-58-mixer-faders) and [pan](specs/desktop-workbench/evidence.md#phase-59-mixer-panning). Check linked instruments, source and master behavior during changes.           |
| [Effect chain], [interface] and definition                                                                                                                                                                                                       | Partial | [Inserts](specs/desktop-workbench/evidence.md#phase-53-mixer-inserts), [interfaces] and [project copies]. Verify same-name effects, bypass, reordering and separate library originals.                                             |
| Routing and [sends]                                                                                                                                                                                                                              | Partial | [Routing](specs/desktop-workbench/evidence.md#phase-61-mixer-routing) and [send edits](specs/desktop-workbench/evidence.md#phase-62-mixer-sends). Check feedback rejection, rename, deletion, restoration and live routing in 102. |
| [Meters] and [settings]                                                                                                                                                                                                                          | Partial | [Readback] and [display](specs/desktop-workbench/evidence.md#phase-65-mixer-meters). Recheck channel attribution, reset, clipping, stale frames and teardown on each platform.                                                     |
| [Layer automation]                                                                                                                                                                                                                               | Partial | [Targets], [display], [Single Line] and [Multi Line]. Exercise missing targets and competing manual writes as new editors land.                                                                                                    |
| [Live controls]                                                                                                                                                                                                                                  | Partial | [Manual controls] and [existing curves]. Verify cancellation, undo and recovery without stale writes.                                                                                                                              |
| [Live insert](../specs/130-live-mixer-effects/contracts/mixer-revision.md), [instrument replacement](../packages/blue-app/src/main/live-orchestra-publication.ts) and [routing revision](../specs/132-dynamic-mixer-routing/contracts/engine.md) | Open    | 100, 101 and 102 respectively. Each needs its own contract and audible before/after, rejection and rollback checks.                                                                                                                |

## Playback and export

Compare the [Project menu](../packages/blue-app/src/main/application-menu.ts), [toolbar](../packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx) and [playback controls](../packages/blue-app/src/renderer/components/menu-bar/PlaybackControls.tsx). Recheck both enabled and disabled actions on the correct project and after moving focus to a floating frame.

| Electron entry                                                                                                                                                   | Status  | Evidence and next check                                                                                                                                                                          |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Render/Stop Project                                                                                                                                              | Partial | [Server Play]. Electron uses F9, GPUI uses Cmd/Ctrl+R. Check ready, preparing, playing, stopping, failure and replay.                                                                            |
| Follow playback by scrolling score                                                                                                                               | Partial | [Transport]. Verify playhead, time cards, scrolling and selection with high zoom.                                                                                                                |
| Enable follow playback on render start                                                                                                                           | Open    | Compare the independent start preference with GPUI’s per-window Follow toggle and restart behavior.                                                                                              |
| Add Marker, Navigate to Next Marker, Navigate to Previous Marker and Rewind to Start                                                                             | Partial | [Marker editing] and [transport](specs/desktop-workbench/evidence.md#phase-15-project-transport). Check Cmd/Ctrl+M, bracket keys and boundary behavior.                                          |
| Toggle Loop Rendering and render range                                                                                                                           | Partial | [Range](specs/project-editing/evidence.md#phase-15-render-range). Verify Cmd/Ctrl+L, undo, loop boundary gaps, stop and replay.                                                                  |
| [Score Object Test]                                                                                                                                              | Open    | Compare generated score text and diagnostics for each supported editor before 92. Test should leave audio stopped.                                                                               |
| [Audition ScoreObjects](../packages/blue-app/src/main/audition-score-objects.ts) and [piano roll audition](../packages/blue-app/src/main/piano-roll-audition.ts) | Open    | Check Cmd/Ctrl+Shift+A separately from local note preview. Verify selection, overlap with Project Play, stop and release.                                                                        |
| [Project Audio](../packages/blue-app/src/main/project-audio-coordinator.ts) and [scheduled Score](../packages/blue-app/src/main/shared-project-playback.ts)      | Partial | [Qualified PianoRoll move] covers a restricted profile. The general Project Audio toggle is pending. In 92–95 verify looping Track media, dependencies, pause, deadlines, handoff and fallback.  |
| [Blue Live toolbar], MIDI Input and All Notes Off                                                                                                                | Open    | Before 104 verify [permissions](../packages/blue-app/src/main/midi-permission.ts) and device loss. In 104 prove note release and independent audio ownership with Score and Clips.               |
| [Generate CSD to Screen]                                                                                                                                         | Open    | Before advanced playback verify the disk profile, Cmd/Ctrl+Shift+G, draft handling and errors.                                                                                                   |
| Generate Realtime CSD to Screen                                                                                                                                  | Partial | [Generated CSD tab](../apps/blue-gpui/README.md#preview-and-edit-blue-projects) previews a realtime result. Check explicit invocation, profile differences and host-required cases.              |
| [Generate CSD to File](../packages/blue-app/src/main/csd-export.ts)                                                                                              | Open    | Before Freeze verify Cmd/Ctrl+G, path choice, cancellation and file content against [generated text](specs/csd-generation/evidence.md#verification).                                             |
| [Render to Disk]                                                                                                                                                 | Open    | [Offline fixtures](specs/csd-generation/evidence.md#verification) prove selected audio. Before Freeze exercise the desktop dialog, options, progress, cancellation, failed output and valid WAV. |
| [Render to Disk and Play](../packages/blue-app/src/main/render-to-disk.ts)                                                                                       | Open    | Verify Shift+F9, automatic playback only on success, stop and release.                                                                                                                           |
| Render to Disk and Open                                                                                                                                          | Open    | Verify the selected external program receives the completed path once. Suppress launch on cancellation or failure.                                                                               |

## Settings, tools and platforms

| Electron entry                                                                                                             | Status  | Evidence and next check                                                                                                                                                                                                                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| View → Zoom In, Zoom Out and Actual Size                                                                                   | Partial | [Zoom checks](changes/add-app-zoom/evidence.md). Keep physical keyboard, display and activation-to-visible latency checks open. Exercise Cmd/Ctrl with +, − and 0 independently of editor zoom.                                                                                                              |
| Window → Editors, Properties, Output, REPL and Reset Windows                                                               | Partial | [Commands](specs/desktop-workbench/evidence.md#phase-37-panel-commands), [docks](specs/desktop-workbench/evidence.md#phase-38-edge-docking), [floating frames](specs/desktop-workbench/evidence.md#phase-39-native-frames) and [layout recovery]. Check physical monitor changes and secondary-window focus. |
| [Settings](../packages/blue-app/src/renderer/components/settings/SettingsApp.tsx)                                          | Open    | In 91 distinguish app defaults, playback, realtime and disk devices, MIDI and utilities from project options. Check the Cmd/Ctrl+Comma shortcut and restart with two open projects.                                                                                                                          |
| [Csound editor commands]                                                                                                   | Partial | [Source editing](../apps/blue-gpui/README.md#edit-csound-text) and [docked score]. [UDO exchange and completion](specs/desktop-workbench/evidence.md#phase-81-udo-exchange-and-completion). Audit opcode help, insertions, custom snippets and Evaluate Code independently.                                  |
| Script → Reinitialize JavaScript Interpreter                                                                               | Open    | Deferred runtime review. Compare state isolation with the [host lifecycle].                                                                                                                                                                                                                                  |
| Script → Reinitialize Jython Interpreter                                                                                   | Open    | Deferred runtime review. Check reset, pending work and diagnostics independently of a new Play session.                                                                                                                                                                                                      |
| Tools → [Code Repository Editor]                                                                                           | Open    | Deferred tools review. Exercise persistence, selected text and insertion into the intended editor.                                                                                                                                                                                                           |
| Tools → [FTable Converter]                                                                                                 | Open    | Deferred tools review. Compare converted tables, invalid input and clipboard.                                                                                                                                                                                                                                |
| Tools → [.csound7rc Editor]                                                                                                | Open    | Deferred tools review. Verify user paths, simultaneous external edits, Cancel and write failure.                                                                                                                                                                                                             |
| [OSC](../packages/blue-app/src/main/osc-control-service.ts) and [MCP](../packages/blue-app/src/main/mcp-server-service.ts) | Open    | Deferred host review. Account for settings, opt-in startup, project ownership, shutdown and restart independently for each service.                                                                                                                                                                          |
| Window → Toggle Dev Tools                                                                                                  | ?       | Electron-specific developer command. Decide whether native diagnostics cover the need at distribution review.                                                                                                                                                                                                |
| Help → Blue Manual and [Csound reference](../packages/blue-app/src/main/csound-manual-service.ts)                          | ?       | Verify packaged Blue documentation and contextual Csound opcode help separately, including missing resources.                                                                                                                                                                                                |
| [About Blue](../packages/blue-app/src/main/about-window.ts) and native application actions                                 | ?       | At distribution review verify version, notices, About and Settings placement, macOS Services, Hide, Hide Others, Show All and Quit.                                                                                                                                                                          |
| [Engine session](../packages/blue-app/src/main/engine-session.ts) on macOS and Linux                                       | Partial | [Project playback] uses [library discovery](../apps/blue-gpui/src/engine/server.rs) and an [exact libzmq check](../rust/crates/blue-host/src/engine/zmq.rs). Qualify packaged discovery, failures, start/stop and replay on each platform.                                                                   |
| [Windows transport](../packages/blue-app/src/main/engine-endpoints.ts)                                                     | Open    | [Host transport](../rust/crates/blue-host/src/engine.rs) currently targets macOS and Linux. Check loopback TCP, owned child teardown, stale replies, meters, controls and scheduling on Windows.                                                                                                             |

For a review, compare the current [menu definitions](../packages/blue-app/src/main/application-menu.ts), [panel registrations](../packages/blue-app/src/shared/workbench-menu.ts), [object choices](../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx) and [editor registry](../packages/blue-app/src/renderer/components/workbench/panels/score-object/editor-registry.tsx) against the tables above. Preserve differences and deferrals with their rationale. Put implementation plans in [OpenSpec changes](changes/) and keep test results with the owning capability.

[arrangement]: specs/desktop-workbench/evidence.md#phase-43-arrangement-editing
[Project Play]: specs/desktop-workbench/evidence.md#phase-71-project-playback
[Score]: ../packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx
[Selection]: specs/desktop-workbench/evidence.md#phase-22-score-selection
[Orchestra]: ../packages/blue-app/src/renderer/components/workbench/panels/OrchestraPanel.tsx
[Global Orchestra]: ../packages/blue-app/src/renderer/components/workbench/panels/GlobalOrchestraPanel.tsx
[Global Score]: ../packages/blue-app/src/renderer/components/workbench/panels/GlobalScorePanel.tsx
[Tables]: ../packages/blue-app/src/renderer/components/workbench/panels/TablesPanel.tsx
[UDOs]: ../packages/blue-app/src/renderer/components/workbench/panels/UserDefinedOpcodePanel.tsx
[Definitions]: specs/desktop-workbench/evidence.md#phase-77-project-udo-definitions
[preview]: specs/desktop-workbench/evidence.md#phase-78-udo-conversion-and-preview
[Project Properties]: ../packages/blue-app/src/renderer/components/workbench/panels/ProjectPropertiesPanel.tsx
[Blue Live]: ../packages/blue-app/src/renderer/components/workbench/panels/BlueLivePanel.tsx
[Live XML]: specs/project-xml/evidence.md#compatibility-and-migration-evidence
[Clips]: ../packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx
[Scratch Pad]: ../packages/blue-app/src/renderer/components/workbench/panels/ScratchPadPanel.tsx
[Text preservation]: specs/project-xml/evidence.md#compatibility-and-migration-evidence
[Score Object Properties]: ../packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectPropertiesPanel.tsx
[Inspector]: specs/project-editing/evidence.md#phase-23-score-object-properties
[Libraries]: ../packages/blue-app/src/renderer/components/workbench/panels/LibrariesPanel.tsx
[Project SoundObjects]: ../packages/blue-app/src/renderer/components/workbench/panels/SoundObjectLibraryPanel.tsx
[Reference resolution]: specs/project-xml/evidence.md#compatibility-and-migration-evidence
[Audio File Player]: ../packages/blue-app/src/renderer/components/workbench/panels/audio-player/AudioPlayerPanel.tsx
[SoundFont Viewer]: ../packages/blue-app/src/renderer/components/workbench/panels/tools/SoundFontViewerPanel.tsx
[Markers]: ../packages/blue-app/src/renderer/components/workbench/panels/MarkersPanel.tsx
[Ruler edits]: specs/project-editing/evidence.md#phase-18-project-markers-and-snap
[Undo History]: ../packages/blue-app/src/renderer/components/workbench/panels/UndoHistoryPanel.tsx
[History]: specs/project-editing/evidence.md#typed-command-rejection-and-history
[MIDI Input]: ../packages/blue-app/src/renderer/components/workbench/panels/MidiInputPanel.tsx
[Score Object Editor]: ../packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectEditorPanel.tsx
[Docked editor]: specs/project-editing/evidence.md#phase-14-docked-score-editor
[editor family]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editor-registry.tsx
[Mixer]: ../packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx
[Channel strips]: specs/desktop-workbench/evidence.md#phase-57-channel-strip-groups-and-gates
[File Manager]: ../packages/blue-app/src/renderer/components/workbench/panels/tools/FileManagerPanel.tsx
[Virtual Keyboard]: ../packages/blue-app/src/renderer/components/workbench/panels/VirtualKeyboardPanel.tsx
[Output]: ../packages/blue-app/src/renderer/components/workbench/panels/output/OutputPanel.tsx
[Engine diagnostics]: specs/desktop-workbench/evidence.md#phase-71-project-playback
[JavaScript Console]: ../packages/blue-app/src/renderer/components/workbench/panels/repl-console/ReplConsolePanel.tsx
[Python Console]: ../packages/blue-app/src/renderer/components/workbench/panels/repl-console/ReplConsolePanel.tsx
[Clojure REPL]: ../packages/blue-app/src/renderer/components/workbench/panels/repl-console/ReplConsolePanel.tsx
[Welcome]: ../packages/blue-app/src/renderer/components/welcome/WelcomeScreen.tsx
[Recent files]: specs/desktop-workbench/evidence.md#workbench-lifecycle-and-recent-publication
[Project sessions]: specs/desktop-workbench/evidence.md#phase-1775-independent-project-sessions
[Import MIDI File]: ../packages/blue-app/src/renderer/components/workbench/panels/MidiImportDialog.tsx
[Typed history]: specs/project-editing/evidence.md#phase-1775-typed-operations-and-undo
[note clipboard]: specs/desktop-workbench/evidence.md#phase-31-piano-roll-clipboard
[GenericScore]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/CodeBackedScoreObjectEditor.tsx
[Create and remove]: specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove
[PianoRoll]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx
[Notes]: specs/desktop-workbench/evidence.md#phase-29-piano-roll-note-creation-and-removal
[timing]: specs/desktop-workbench/evidence.md#phase-36-piano-roll-timing
[scheduled move]: specs/desktop-workbench/evidence.md#phase-74-scheduled-score
[PatternObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PatternObjectEditor.tsx
[Grid]: specs/desktop-workbench/evidence.md#phase-24-patternobject-grids
[rows]: specs/desktop-workbench/evidence.md#phase-26-pattern-rows-and-dimensions
[PolyObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PolyObjectScoreObjectEditor.tsx
[Nested targets]: specs/project-editing/evidence.md#phase-1775-stable-project-targets
[AudioFile]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/FileBackedScoreObjectEditor.tsx
[WAV subset]: specs/host-execution/evidence.md#execution-and-resource-lifetime
[External]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/ExternalScoreObjectEditor.tsx
[JMask]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/JMaskEditor.tsx
[LineObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/LineObjectEditor.tsx
[Machine]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx
[PythonObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/CodeBackedScoreObjectEditor.tsx
[JavaScriptObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/JavaScriptObjectEditor.tsx
[TrackerObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/TrackerObjectEditor.tsx
[ZakLineObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/ZakLineObjectEditor.tsx
[Score Manager]: ../packages/blue-app/src/renderer/components/workbench/panels/score/ScoreManagerDialog.tsx
[Score settings]: ../packages/blue-app/src/renderer/components/workbench/panels/score/ScoreSettingsDialog.tsx
[rulers]: ../packages/blue-app/src/renderer/components/workbench/panels/score/RulerConfigDialog.tsx
[snap]: specs/project-editing/evidence.md#phase-18-project-markers-and-snap
[Edit Tempo Map]: ../packages/blue-app/src/renderer/components/workbench/panels/score/TempoMapEditorDialog.tsx
[tempo line]: ../packages/blue-app/src/renderer/components/workbench/panels/score/TempoLineView.tsx
[Edit Time Signature Map]: ../packages/blue-app/src/renderer/components/workbench/panels/score/MeterMapEditorDialog.tsx
[Selection and object menu]: ../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx
[properties]: specs/project-editing/evidence.md#phase-23-score-object-properties
[Pattern layers]: ../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/PatternsLayerGroupCanvas.tsx
[Tracks]: ../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx
[Track gates]: specs/desktop-workbench/evidence.md#phase-57-channel-strip-groups-and-gates
[Note processors]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/note-processors
[Piano roll settings]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx
[Scales]: specs/desktop-workbench/evidence.md#phase-33-piano-roll-scales
[field definitions]: specs/desktop-workbench/evidence.md#phase-34-piano-roll-field-definitions
[templates]: specs/desktop-workbench/evidence.md#piano-roll-text-preservation
[ClojureObject]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/ClojureObjectEditor.tsx
[Sound automation]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/SoundAutomationPanel.tsx
[Missing Audio Assets]: ../packages/blue-app/src/renderer/components/workbench/panels/MissingAudioAssetsModal.tsx
[Rooted media access]: specs/host-execution/evidence.md#phase-59-project-audio-access
[AudioClip]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx
[waveform]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx
[frozen originals]: ../packages/blue-data/src/sound-objects/frozen-sound-object.ts
[GenericInstrument]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/GenericInstrumentEditor.tsx
[Row operations and render]: specs/desktop-workbench/evidence.md#phase-43-arrangement-editing
[BlueSynthBuilder]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueSynthBuilderEditor.tsx
[Instrument drafts]: specs/desktop-workbench/evidence.md#phase-46-bluesynthbuilder-instruments
[controls]: specs/desktop-workbench/evidence.md#phase-47-performance-controls
[BSB designer]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx
[presets]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/PresetsManagerDialog.tsx
[Design mode]: specs/desktop-workbench/evidence.md#phase-49-bsb-design-mode
[BlueX7]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueX7Editor.tsx
[PythonInstrument]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/PythonInstrumentEditor.tsx
[JavaScriptInstrument]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/JavaScriptInstrumentEditor.tsx
[UDO workspace]: ../packages/blue-app/src/renderer/components/workbench/panels/udo/UdoWorkspacePanel.tsx
[Style and Test Opcode]: specs/desktop-workbench/evidence.md#phase-78-udo-conversion-and-preview
[Embedded instrument UDOs]: ../packages/blue-app/src/renderer/components/workbench/panels/orchestra/EmbeddedUdoPanel.tsx
[Project effect definition]: ../packages/blue-app/src/renderer/components/effect-editor/EffectEditorPanel.tsx
[New effects]: specs/desktop-workbench/evidence.md#phase-60-project-effects
[definition editing]: specs/desktop-workbench/evidence.md#phase-56-effect-definitions
[Embedded effect UDOs]: ../packages/blue-app/src/renderer/components/effect-editor/EffectEditorPanel.tsx
[Effect drafts]: specs/desktop-workbench/evidence.md#phase-56-effect-definitions
[Library editors]: ../packages/blue-app/src/renderer/components/libraries/LibraryItemEditorPanel.tsx
[Project SoundObjects and Instances]: ../packages/blue-app/src/renderer/components/workbench/panels/SoundObjectLibraryPanel.tsx
[Score transfers]: ../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/use-score-library-transfer.tsx
[Blue Share]: ../packages/blue-app/src/renderer/components/blueshare/BlueShareDialog.tsx
[Gates]: specs/desktop-workbench/evidence.md#phase-57-channel-strip-groups-and-gates
[Effect chain]: ../packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx
[interface]: ../packages/blue-app/src/renderer/components/effect-editor/EffectInterfacePanel.tsx
[interfaces]: specs/desktop-workbench/evidence.md#phase-55-effect-interfaces
[project copies]: specs/desktop-workbench/evidence.md#phase-60-project-effects
[sends]: ../packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerSendDialogs.tsx
[Meters]: ../packages/blue-app/src/renderer/components/workbench/panels/mixer/MeterCanvas.tsx
[settings]: ../packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerSettingsDialog.tsx
[Readback]: specs/desktop-workbench/evidence.md#phase-64-engine-meter-readback
[Layer automation]: ../packages/blue-app/src/renderer/components/workbench/panels/score/automation
[Targets]: specs/desktop-workbench/evidence.md#phase-67-layer-automation-menu
[display]: specs/desktop-workbench/evidence.md#phase-68-score-display-modes
[Single Line]: specs/desktop-workbench/evidence.md#phase-69-single-line-editing
[Multi Line]: specs/desktop-workbench/evidence.md#phase-70-multi-line-editing
[Live controls]: ../packages/blue-app/src/main/score-automation-runtime-sync.ts
[Manual controls]: specs/desktop-workbench/evidence.md#phase-72-live-project-controls
[existing curves]: specs/desktop-workbench/evidence.md#phase-73-live-automation
[Server Play]: specs/desktop-workbench/evidence.md#phase-71-project-playback
[Transport]: specs/desktop-workbench/evidence.md#electron-transport-comparison
[Marker editing]: specs/project-editing/evidence.md#phase-18-project-markers-and-snap
[Score Object Test]: ../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/useScoreObjectTest.ts
[Qualified PianoRoll move]: specs/desktop-workbench/evidence.md#phase-74-scheduled-score
[Blue Live toolbar]: ../packages/blue-app/src/renderer/components/menu-bar/ToolbarBlueLive.tsx
[Generate CSD to Screen]: ../packages/blue-app/src/renderer/components/workbench/panels/GeneratedCsdModal.tsx
[Render to Disk]: ../packages/blue-app/src/renderer/components/workbench/panels/RenderToDiskDialog.tsx
[layout recovery]: specs/desktop-workbench/evidence.md#phase-40-layout-preferences
[Csound editor commands]: ../packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-menu.ts
[docked score]: specs/project-editing/evidence.md#phase-14-docked-score-editor
[host lifecycle]: specs/host-execution/evidence.md#execution-and-resource-lifetime
[Code Repository Editor]: ../packages/blue-app/src/renderer/components/workbench/panels/code-repository/CodeRepositoryDialog.tsx
[FTable Converter]: ../packages/blue-app/src/renderer/components/workbench/panels/tools/FTableConverterModal.tsx
[.csound7rc Editor]: ../packages/blue-app/src/renderer/components/workbench/panels/tools/CsoundRCEditorModal.tsx
[Project playback]: specs/host-execution/evidence.md#phase-71-owned-project-passes
