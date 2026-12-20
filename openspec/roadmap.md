# Rust development roadmap

Use [current capabilities](specs/) for behavior, [active changes](changes/) for scope and [delivery](delivery.md) for the workflow. Review this page when a capability lands or priorities change. Keep detailed plans in their changes and verification in capability evidence. The sequence below is provisional and never authorizes edits or commits by itself.

## Starting point

Through Phase 65.5, the workbench has separate project sessions, stable placement identities, reversible operations, markers and snap, and GenericScore creation, duplication, removal, movement and resizing. [PatternObject grids](specs/project-editing/evidence.md#phase-24-patternobject-grids) support step painting, row mute, [row text](specs/project-editing/evidence.md#phase-25-pattern-row-text) and [row and grid edits](specs/project-editing/evidence.md#phase-26-pattern-rows-and-dimensions). [Object properties](specs/project-editing/evidence.md#phase-23-score-object-properties) support placed GenericScores, PolyObjects, PatternObjects and PianoRolls, including nested timelines. The piano roll supports [selecting and moving](specs/project-editing/evidence.md#phase-27-piano-roll-note-movement) a note and [resizing either edge](specs/desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing). It also supports [drawing and removing notes](specs/project-editing/evidence.md#phase-29-piano-roll-note-creation-and-removal) with stable runtime keys. [Chord editing](specs/project-editing/evidence.md#phase-30-piano-roll-group-edits) adds rectangle selection, Shift-click, Select All and single-step group moves, trims and removals. The [note clipboard](specs/project-editing/evidence.md#phase-31-piano-roll-clipboard) supports copy, cut and paste across placements in the same project window. The [PianoRoll Properties tab](specs/desktop-workbench/evidence.md#phase-32-piano-roll-properties) edits the instrument, note template, base frequency, pitch method and transposition. [Scale import and reset](specs/project-editing/evidence.md#phase-33-piano-roll-scales) preserve authored note coordinates and keys. [Additional Fields](specs/project-editing/evidence.md#phase-34-piano-roll-field-definitions) supports editing definitions without losing existing values. [Note values and overrides](specs/project-editing/evidence.md#phase-35-piano-roll-note-values) support per-note templates and group field changes. [Snap and ruler controls](specs/desktop-workbench/evidence.md#phase-36-piano-roll-timing) support a per-roll grid and local or inherited ruler rows. [Text editing](specs/project-editing/evidence.md#piano-roll-text-preservation) preserves template separators and legacy field names. [Group edits](specs/project-editing/evidence.md#phase-22-group-edits) support multiple selection, cross-layer moves and a per-window score clipboard. [Layer headers](specs/project-editing/evidence.md#phase-21-layer-controls) support names, colors, mute, solo and row height. See [project editing](specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) and [desktop evidence](specs/desktop-workbench/evidence.md). Electron is still the shipped app and the visual and behavioral reference.

## Piano roll follow-ups

The planned editing sequence is complete. Treat note audition as a separate playback decision. Electron's **Test** command previews generated score text. Decide on that command and local magnification separately from audition and app zoom.

The working examples make the effects of an edit observable. Two distinct projects with PatternObject data and five of eight with PianoRoll data already generate without hosts. Use direct placements in the dedicated examples. Library objects, instances and pattern sources need explicit editing contracts. New script runtimes are separate from these changes.

## Workbench windows before Orchestra

The [Phase 37 baseline and panel registry](specs/desktop-workbench/evidence.md#phase-37-panel-commands) establish timeline redraw counts and the supported shortcuts. For further panels, start from [Electron's workbench](../packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx), [floating origins](../packages/blue-app/src/renderer/components/workbench/floating-origin.ts), [Window menu](../packages/blue-app/src/shared/workbench-menu.ts) and the [verified window checklist](../specs/055-window-float-dock-parity/parity-review.md). Keep Electron startup visibility, including on-demand Orchestra.

1. Phase 37 added stable panel keys, project-scoped Window commands, close and reopen, and accelerators for supported panels. Keep native macOS menus.
2. [Phase 38](specs/desktop-workbench/evidence.md#phase-38-edge-docking) added auxiliary tab and group moves across left, bottom and right, empty edge targets, sizing, minimization, slideouts, pin and group restore. Kit’s maximize control and Shift+Escape toggle group fullscreen independently of app zoom.
3. [Phase 39](specs/desktop-workbench/evidence.md#phase-39-native-frames) added native frames, guarded close, partial and group docking, keyboard routing and shared project and playback ownership.
4. [Phase 40](specs/desktop-workbench/evidence.md#phase-40-layout-preferences) added versioned preferences for dock layouts, return positions and floating frames. Reset Windows preserves editing state and restores defaults across restarts. Physical multi-display and cross-platform checks remain open.

Restore the panel shortcuts omitted from Electron as panels become available. Java Blue `3ca3f405` registers these in NetBeans layer files and TopComponent annotations. Check dispatch from code editors and floating frames, conflicts and duplicate prevention. Verify the older F6 audio-player registration separately.

| Shortcut                              | Panel                                                                                         |
| ------------------------------------- | --------------------------------------------------------------------------------------------- |
| Cmd/Ctrl+1 through 8                  | Score, Orchestra, UDOs, Tables, Global Orchestra, Global Score, Project Properties, Blue Live |
| Cmd/Ctrl+Shift+E and Cmd/Ctrl+Shift+O | Score Object Editor and Output                                                                |
| F3, F4, Shift+F4                      | Score Object Properties, Project SoundObjects, Markers                                        |
| F5, Shift+F5                          | Scratch Pad, Mixer                                                                            |

## Instrument, effect and automation milestones

Keep parameter identities usable for automation from the first assignment. Split each milestone into independently testable OpenSpec changes. Use Electron for layout and behavior at ordinary and constrained sizes and zoom. Check typed history, dirty state, cancellation, reload and native/WASM differentials with live TypeScript where affected. Require separate engine evidence for sound.

1. **Orchestra and arrangement.** [Phase 41](specs/project-editing/evidence.md#phase-41-arrangement-operations) added typed assignment operations, document-local history and native and WASM parity. [Phase 42](specs/desktop-workbench/evidence.md#phase-42-orchestra-editor) added the split table and GenericInstrument editor. [Phase 43](specs/desktop-workbench/evidence.md#phase-43-arrangement-editing) added row commands and verified a saved and reopened instrument with an offline Blue Engine render. Track other instrument-specific editors separately.
2. **Shared BSB controls and instrument editing.** Existing instruments open in performance mode. [Phase 44](specs/project-xml/evidence.md#phase-44-multi-value-controls) added shared XML and [CSD](specs/csd-generation/evidence.md#phase-44-control-bindings) support for horizontal and vertical banks and XY controllers. [Phase 45](specs/project-editing/evidence.md#phase-45-control-edits) added detached interfaces, reversible parameter edits and preset recall. [Phase 46](specs/desktop-workbench/evidence.md#phase-46-bluesynthbuilder-instruments) added the Orchestra editor, nested knob gestures, preset selection and an offline gain check. [Phase 47](specs/desktop-workbench/evidence.md#phase-47-performance-controls) added slider banks, XY, selectors, text, file and envelope editing with shared sizing and history. Carry forward the distinction between stored group minima and actual control bounds into the designer and effect editor.
3. **BSB interface designer.** [Phase 48](specs/project-editing/evidence.md#phase-48-bsb-interface-authoring) supplies typed creation, sizing, movement, scalar properties, grid and guarded removal in project history. [Phase 49](specs/desktop-workbench/evidence.md#phase-49-bsb-design-mode) adds Edit Mode, selection, creation, move, resize, removal, breadcrumbs, scalar properties, grid and keyboard nudging to the performance view. [Phase 50](specs/desktop-workbench/evidence.md#phase-50-bsb-selection-tools) adds marquee and Shift selection, clipboard, alignment, distribution, nested grouping and the font chooser. [Phase 51](specs/desktop-workbench/evidence.md#phase-51-bsb-preset-management) adds capture, update, synchronization, folder management and preset file transfer. Follow up with editors for slider bank counts, dropdown items and line definitions. Preserve IDs and bindings on moves, rekey copies, check names and linked automation and presets, and commit once per gesture. Test cancellation, stale targets and design through performance and reopen on a nested group.
4. **Effect editing.** [Phase 52](specs/project-editing/evidence.md#phase-52-mixer-entry-identity) added stable identities and reversible insert operations. [Phase 53](specs/desktop-workbench/evidence.md#phase-53-mixer-inserts) added the Mixer slideout, Shift+F5, bypass, movement and removal. [Phase 54](specs/project-editing/evidence.md#phase-54-project-effects) added atomic effect editing and verified offline gain. [Phase 55](specs/desktop-workbench/evidence.md#phase-55-effect-interfaces) added fitted effect windows with shared performance controls. [Phase 56](specs/desktop-workbench/evidence.md#phase-56-effect-definitions) added the staged Interface, Code and Comments editors and a read-only UDO view. Two same-name inserts stay independent through save and undo. Schedule library copies and import separately, preserving original library entries. Complete embedded opcode authoring with the shared UDO editor.
5. **Mixer.** The [mixer phases](#mixer-implementation-sequence) extend the existing panel through channel editing, project effect transfer, routing, sends and measured levels.
6. **Phase 65.5 — Rust engineering stabilization.** [Verification and measurements](specs/rust-development/evidence.md#phase-655-engineering-stabilization) cover independent builds, editor transitions and effect history.
7. **Score automation and realtime playback.** The [joint plan](#score-automation-and-realtime-playback) connects layer editing to measured sound, live controls and scheduled Score revisions.

### Mixer implementation sequence

The Mixer sequence is complete through Phase 65. Each phase below links to its verification results. Start with the [insert study](../rust/fixtures/mixer-insert-study.blue) on a disposable copy. Open Mixer with Shift+F5. Its two Gain inserts have the same caption and different owners.

| Phase | OpenSpec change                                                                         | Acceptance example                                                                          |
| ----- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| 57    | [Phase 57](specs/desktop-workbench/evidence.md#phase-57-channel-strip-groups-and-gates) | Mute a linked Audio strip, solo a wet return, save, undo and restore both views.            |
| 58    | [Phase 58](specs/desktop-workbench/evidence.md#phase-58-mixer-faders)                   | Drag and enter gain precisely, cancel a gesture and measure the saved gain in a WAV.        |
| 59    | [Phase 59](specs/desktop-workbench/evidence.md#phase-59-mixer-panning)                  | Compare mono, Balance, Stereo Pan and Dual Pan using separate output signals.               |
| 60    | [Phase 60](specs/desktop-workbench/evidence.md#phase-60-project-effects)                | Create a project effect and edit two independent copies on different strips.                |
| 61    | [Phase 61](specs/desktop-workbench/evidence.md#phase-61-mixer-routing)                  | Rename and remove a return with multiple incoming paths, reject feedback and undo exactly.  |
| 62    | [Phase 62](specs/desktop-workbench/evidence.md#phase-62-mixer-sends)                    | Hear the difference between Pre and Post, and reject a paste to a replaced return.          |
| 63    | [Phase 63](specs/csd-generation/evidence.md#phase-63-mixer-meter-generation)            | Compare opt-in taps and typed bindings with TypeScript. Keep disk CSD unchanged.            |
| 64    | [Phase 64](specs/desktop-workbench/evidence.md#phase-64-engine-meter-readback)          | Read real levels from the playing engine and discard late frames across stop and replay.    |
| 65    | [Phase 65](specs/desktop-workbench/evidence.md#phase-65-mixer-meters)                   | Verify meter profiles, clipping, reset and signal attribution in docked and floating views. |

Phase 57 supplies stable targets for the remaining strip and routing edits. Phase 58 supplies the gesture rules for pan and sends. Phase 62 uses the clipboard from Phase 60 and the validator from Phase 61. Metering uses the compiler bindings from Phase 63, the measured engine frames from Phase 64 and the [project preferences](specs/project-editing/evidence.md#phase-65-mixer-meter-preferences) from Phase 65.

### Engineering baseline before automation

Phase 65.5 is complete. Use the [standalone source check](../rust/README.md#standalone-builds), [desktop checks](../apps/blue-gpui/README.md#checks) and full live comparisons. The [effects experiment](specs/rust-development/evidence.md#effect-storage-experiment) retained boxed effects and reuses the detached candidate for batched value and definition edits. Keep compact inverses and explicit dependencies for new editors. The [archive prerequisites](specs/rust-development/evidence.md#integrated-checks-and-archive-prerequisites) include ten Electron-only originals. Keep both source trees and today's release defaults.

### Score automation and realtime playback

Phases 66–74 are complete for the qualified profiles below. The ordinary server plays authored automation and reconciles supported manual controls, gates and existing curves. A separate shared session accepts one direct PianoRoll with a numeric GenericInstrument, constant tempo and no Mixer or Tracks. Only a confirmed move ahead of both possible onsets guarantees a single future attack. Continue to test generated CSD, receipts and captured sound separately.

| Phase | Evidence                                                                                                      | Acceptance example                                                                                                                             |
| ----- | ------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| 66    | [Automation targets and assignments](specs/project-editing/evidence.md#phase-66-score-automation-assignments) | Assign an existing fader at its manual value, move a line between layers, save and undo. Verify Track-owned instruments and BlueX7 separately. |
| 66.5  | [First audible curve](specs/host-execution/evidence.md#phase-665-realtime-automation-proof)                   | Measure two gain plateaus and a ramp on an ordinary server. A frozen value must fail the same check.                                           |
| 67    | [Layer A menu](specs/desktop-workbench/evidence.md#phase-67-layer-automation-menu)                            | Distinguish same-name effects, reassign a line, recover from a missing reference and reopen the selected line.                                 |
| 68    | [Score display modes](specs/desktop-workbench/evidence.md#phase-68-score-display-modes)                       | Compare Score, Single Line and Multi Line geometry, clipped points and units in docked and floating views.                                     |
| 69    | [Point and single-line editing](specs/desktop-workbench/evidence.md#phase-69-single-line-editing)             | Insert and drag, snap, cancel, move a range and undo. Verify quantization after reload and protect the unselected curve.                       |
| 70    | [Multi-line transforms](specs/desktop-workbench/evidence.md#phase-70-multi-line-editing)                      | Move or scale several lines with selected objects and clips in one edit. Reject a partially representable group without changing anything.     |
| 71    | [Project Play on the server](specs/desktop-workbench/evidence.md#phase-71-project-playback)                   | Hear automation from the normal Play action. Verify nonzero start, loop, meters, host grants, failure, stop and replay.                        |
| 72    | [Live manual controls and gates](specs/desktop-workbench/evidence.md#phase-72-live-project-controls)          | Change a fader or linked mute during a held note. Cancel and undo while protecting automated controls.                                         |
| 73    | [Live curve reconciliation](specs/desktop-workbench/evidence.md#phase-73-live-automation)                     | Change existing curves without retriggering notes. Keep a mixed or uncertain update out of the confirmed state and offer replay.               |
| 74    | [Scheduled Score revisions](specs/desktop-workbench/evidence.md#phase-74-scheduled-score)                     | Adopt a future note move on a qualified shared session. Check the new attack and uninterrupted held note against engine frames.                |

**Playback boundaries.** Follow the [engine contracts](../native/blue-engine/README.md). Ordinary curves use elapsed seconds from the effective pass origin. Scheduled Score uses project beats and an applied revision. Never let both writers drive a control. Confirm readiness, cancellation and final applied state independently of saved history. Retain raw CSD, disk rendering and the existing script and media authorization boundaries.

Use the generation manifest entries for `blueLiveMidi.blue`, `mixer.blue` and `patternsLayerGroupExample.blue`. The last includes five BSB instruments and five effects. Keep the Python-dependent `automation1.blue` as a separate host case. Reuse [Rust parity](../rust/parity/), the [insert study](../rust/fixtures/mixer-insert-study.blue) and linked Track fixtures. Require fresh running Electron captures and matching GPUI states for each visible change, including zoom and detached frames.

## Next rounds toward Electron parity

Update the [Electron parity inventory](electron-parity.md) with each phase, including source entry points, unverified commands and evidence for the complete user workflow. These are provisional priorities. Scope and verify each slice separately. First finish the UDO and Orchestra authoring path so a composer can write a definition, call it from an instrument, save, reopen and hear it on Play. Use the [same-name UDO study](../rust/fixtures/project-udos.blue), Electron’s [workspace](../packages/blue-app/src/renderer/components/workbench/panels/udo/UdoWorkspacePanel.tsx), [embedded panel](../packages/blue-app/src/renderer/components/workbench/panels/orchestra/EmbeddedUdoPanel.tsx) and current data package as references. Preserve keyboard access, project history, draft recovery, direct comparison of generated text, and actual audio checks when claiming sound.

### Project and embedded UDOs

| Phase | Work                                                                                                        | Acceptance example                                                                                                                                         |
| ----- | ----------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 75    | [Project UDO text](specs/project-editing/evidence.md#phase-75-project-udo-text)                             | Edit only the second overload. Verify identity, both declaration styles, save, undo, XML and generated CSD across hosts.                                   |
| 76    | [Project UDO workspace](specs/desktop-workbench/evidence.md#phase-76-project-udo-workspace)                 | Open from Window or Cmd/Ctrl+3, select an existing row and edit Code and Comments. Protect pending edits across selection, save, undo and floating frames. |
| 77    | [Definition and list commands](specs/desktop-workbench/evidence.md#phase-77-project-udo-definitions)        | Add, rename, edit signatures, duplicate, reorder, remove and resize the list split. Preserve overloads, guard destructive edits and rekey copies.          |
| 78    | [Style conversion and Test Opcode](specs/desktop-workbench/evidence.md#phase-78-udo-conversion-and-preview) | Compare generated text and conversion diagnostics. Keep unsupported declarations intact. Test Opcode previews source independently of Play.                |
| 79    | [Embedded instrument UDOs](specs/desktop-workbench/evidence.md#phase-79-instrument-opcode-editing)          | Reuse the editor for Generic and BlueSynthBuilder instruments. Keep copied owners independent, preserve aliases and render a calling instrument.           |
| 80    | [Embedded effect UDOs](specs/desktop-workbench/evidence.md#phase-80-effect-opcode-editing)                  | Edit within the existing effect transaction. Verify cancel, reordering, same-name instances, undo and a rendered gain change.                              |
| 81    | [UDO transfers and completion](specs/desktop-workbench/evidence.md#phase-81-udo-exchange-and-completion)    | Implement clipboard and file transfers, prepare library insertion for Phase 85 and test overload-aware completion in project and local scopes.             |

### Phase 81.5 — Score authoring from New Project

[Checks and remaining differences](specs/desktop-workbench/evidence.md#phase-815-score-authoring)

1. Compare absent and empty Score and arrangement sections with both loaders. Enable the [Score Manager](../packages/blue-app/src/renderer/components/workbench/panels/score/ScoreManagerDialog.tsx) and layer/group insertion, removal and reordering. Verify stable identities, nested references, cancellation, history and save/reopen.
2. Expand [Add SoundObject](../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx) from GenericScore to PianoRoll, PatternObject and nested PolyObject. Track all fourteen choices individually in the [matrix](electron-parity.md#score-creation-matrix).
3. Begin the [cumulative desktop acceptance](electron-parity.md#cumulative-desktop-acceptance) from a new project. Keep later steps open until tempo and meter, Play and verified WAV export work from within the app.

### Unified Libraries

Use Electron’s [Unified Libraries](../specs/060-unified-libraries/spec.md) and [Libraries panel](../packages/blue-app/src/renderer/components/workbench/panels/LibrariesPanel.tsx) as the reference. Cover Instruments, UDOs, Effects and SoundObjects. Keep user storage separate from project history. Exercise real project copies, standalone resources, reopen and recovery without writing to an existing Java or Electron library during tests.

- [Phase 82](specs/desktop-workbench/evidence.md#phase-82-shared-library-storage) uses the **same SQLite database and migration system as Electron**. Resolve [Electron’s user data directory](../packages/blue-app/src/main/main.ts), open its `blue_libraries.sqlite` and honor `blue-libraries-state.json` and the legacy `~/.blue` sources. Keep [the ordered schema migrations](../packages/blue-app/src/main/unified-library/schema.ts), fixed root IDs, Machine metadata upgrade, transactional `user_version`, WAL and [one-time Java migration](../packages/blue-app/src/main/unified-library/service.ts) compatible. Preserve existing items, recovery state and originals. Verify opening and editing the same disposable database from both apps, upgrades, repeat startup, concurrent access, failure rollback and refusal of newer schemas. Project scope remains backed by the active project.
- [Phase 83](specs/desktop-workbench/evidence.md#phase-83-library-panels) introduces the dockable Libraries panel, scope and type navigation, search, selection and preview. Compare wide, constrained and floating states, keyboard focus and empty results.
- Keep [Project SoundObjects](../packages/blue-app/src/renderer/components/workbench/panels/SoundObjectLibraryPanel.tsx) separate from Libraries in 83–85, as registered in the [Window menu](../packages/blue-app/src/shared/workbench-menu.ts). Verify shared definitions, linked Instances and independent copies, propagation, safe deletion, transfer and undo through project history.
- [Phase 84](specs/desktop-workbench/evidence.md#phase-84-user-library-editors) adds the four library item editors, organization and draft handling. Share the existing editors where possible. Verify Apply, Cancel, close, independent copies and concurrent project windows.
- [Phase 85](specs/desktop-workbench/evidence.md#phase-85-library-transfers) connects contextual insertion, copy, cut, paste and drag-and-drop across project and user scopes, including the UDO transfers prepared in Phase 81. Verify destination eligibility, identity remapping, dependencies, undo and failed transfers.
- [Phase 86](specs/desktop-workbench/evidence.md#phase-86-library-exchange-and-recovery) covers import, export, name conflicts and storage recovery. Test malformed resources, external changes and interrupted writes. Protect both the original and any recoverable draft.

### Orchestra and project authoring

- [Phase 87](specs/desktop-workbench/evidence.md#phase-87-bluesynthbuilder-creation-and-conversion) adds BlueSynthBuilder creation and guarded conversion from GenericInstrument. Keep comments, globals, body, local UDOs, assignment identity and linked routes. Prove undo, reload and an offline render.
- [Phase 88](specs/desktop-workbench/evidence.md#phase-88-instrument-replacement-and-transfers) completes the supported [Arrangement row menu](../packages/blue-app/src/renderer/components/workbench/panels/orchestra/ArrangementContextMenu.tsx). Replace with Generic keeps the assignment. Cut publishes a reusable detached instrument only after deletion succeeds. Distinguish Paste into a numeric gap from a standalone `.binstr` import after the clicked row. Test stale targets, existing output files, linked Tracks, automation, mixer references, pending drafts, independent library originals and exact undo.
- [Phase 89](specs/desktop-workbench/evidence.md#phase-89-bluex7-instrument-editing) follows [BlueX7Editor](../packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueX7Editor.tsx). First create a voice and edit operators, envelopes, common controls and post-processing through history. Then import SysEx voices and banks with a preview, cancellation and precise invalid-file diagnostics. Verify a known voice through XML, the bundled orchestra, CSD and a measured offline render. Exercise standalone transfers for this family.
- [Phase 90](specs/desktop-workbench/evidence.md#phase-90-script-instrument-editing) adds Python and JavaScript instrument creation and source editing, including standalone transfers. Compare editor controls and script fields separately for each language. Preserve unavailable source through undo and reopen. Opening a project or selecting an instrument must never execute scripts. Verify permitted host runs separately from editing, retaining the current desktop execution boundaries.
- [Phase 91](specs/desktop-workbench/evidence.md#phase-91-project-code-panes) adds Tables, Global Orchestra and Global Score. [Project Properties](specs/desktop-workbench/evidence.md#phase-91-project-properties) covers project metadata, realtime and disk settings, media and Clojure declarations. Keep Program Settings separate.

### Score, media and live playback

- [Phase 91.5](specs/desktop-workbench/evidence.md#phase-915-tempo-and-meter-editing) adds beat-based tempo and meter editing. The [New Project scenario](electron-parity.md#cumulative-desktop-acceptance) covers instrument, placement and map changes through reload. Expand the combined test to include note and layer revision, and desktop export when available.
- [Phase 92](specs/csd-generation/evidence.md#phase-92-linked-track-loops) plays linked Track loops over the original short files. Disk and server checks cover seek, release, mute and solo.
- [Phase 93](specs/csd-generation/evidence.md#phase-93-scheduled-startup-dependencies) qualifies scheduled instrument and mixer dependencies and preserves compatible control delivery.
- [Phase 94](specs/csd-generation/evidence.md#phase-94-shared-stock-score) prepares shared stock Score playback and verifies parked and paused positions, completion and device ownership.
- [Phase 95](specs/csd-generation/evidence.md#phase-95-prepared-track-media) admits one prepared fixed-tempo Track clip and verifies reader ownership, timing and release. Before expanding the profile, cover multiple readers, tempo changes during playback, continuous handoff and the Project Audio controls. Existing Mixer controls keep their ordinary writer.
- [Phase 96](specs/desktop-workbench/evidence.md#phase-96-clip-grid-authoring) builds the [Clips grid and scene editor](../specs/125-clips-scene-authoring/spec.md). Author and reopen bins, slots, clips and scenes. Cover selection, reordering, naming, duplication, deletion and undo before launching audio.
- [Phase 97](specs/desktop-workbench/evidence.md#phase-97-clip-transfers) connects [library and grid transfers](../specs/128-library-grid-transfers/spec.md). Drag a library SoundObject or Score placement into a bin and place a clip or finite scene pass back at a Score beat. Check stale drops, copying and history.
- [Phase 98](specs/desktop-workbench/evidence.md#phase-98-clip-and-scene-launch) adds Clip and scene launching, quantization, release and confirmed playback feedback.
- [Phase 99](specs/desktop-workbench/evidence.md#phase-99-score-and-clips-handoff) adds handoff between Score and Clips. Compare real engine captures through stop, cancellation and replay.
- [Phase 100](specs/desktop-workbench/evidence.md#phase-100-live-mixer-effects) reserves an empty Master post-effect site on a qualified stereo mixer. Verify insertion, bypass and removal against `live-mixer-v2`.
- [Phase 101](specs/desktop-workbench/evidence.md#phase-101-live-instrument-replacement) replaces a qualified GenericInstrument definition during scheduled playback. Check held voices and future notes separately.
- [Phase 102](specs/desktop-workbench/evidence.md#phase-102-live-mixer-routing) reassigns channel outputs between existing destinations under `live-mixer-routing-v1`. Check graph validity and audible adoption.

Each phase needs a negotiated engine contract, audible evidence and recovery after rejection. Keep Blue Live, local audition and project permission decisions separate.

### Sharing and live performance

- [Phase 103](specs/desktop-workbench/evidence.md#phase-103-blue-share) covers [BlueShare](../specs/117-blueshare-parity/spec.md) as a separate library workflow. Verify browsing and preview, controlled import, attribution and explicit publication. Use isolated fixtures for remote actions.
- [Phase 103.5](specs/desktop-workbench/evidence.md#phase-1035-managed-midi-input) qualifies managed note input, the virtual keyboard and project MIDI mapping. Check physical device permission, selection, disconnection and release separately.
- [Phase 104](specs/desktop-workbench/evidence.md#phase-104-blue-live-workspace) covers [Blue Live](../specs/065-blue-live-parity/spec.md), its performance controls, authoring, triggering and scene transfers. Qualify [audio sharing](../specs/133-share-bluelive-audio/spec.md) independently and verify release, stop and ownership changes with Score and Clips.
- [Phase 104.5](specs/rust-development/evidence.md#phase-1045-desktop-host-reliability) checks reliability before broadening playback. Stress delayed and hung library and Blue Share requests, rapid search, concurrent windows, close/reopen, stale replies, cancellation and unrelated executor progress. Measure queue contention before changing ownership. Drain stderr concurrently into bounded, sanitized failure diagnostics and test flooding, crashes, uncertain writes and reconciliation without replay or disclosure. Validate the ZeroMQ option length, name SIGTERM, recover poisoned layout waits and verify shutdown. Retain the 4.3.5 pin. Check semantic palette names against Electron and review ownership where changed.
- Also in 104.5, enforce the reviewed Unified Libraries and Blue Share exceptions with automated positive and negative tests for new Node launches, helper entry points or responsibilities, production Electron/TypeScript imports and packaged JavaScript. Preserve existing developer tooling, WASM and reference tests.

### Playback and mixer expansion

- [Phase 105](specs/desktop-workbench/evidence.md#phase-105-ordered-live-master-effects) extends live Master effects to additional qualified chains and processors. Prove audible adoption, bypass and recovery without losing existing controls.
- [Phase 106](specs/desktop-workbench/evidence.md#phase-106-multiple-live-mixer-destinations) extends live routing beyond a single return and tests mixed graphs, channel state, feedback rejection and stale revisions.
- [Phase 107](specs/desktop-workbench/evidence.md#phase-107-powered-score-participation) expands managed playback ownership and input across Score, Clips and Blue Live. Test stop, panic, release, handoff and device loss separately.

### File workflows and rendering

- [Phase 108](specs/desktop-workbench/evidence.md#phase-108-file-sources-and-project-reversion) covers Open Example, Revert and controlled CSD or paired ORC/SCO import. Check dirty prompts, relative paths and conflicting edits.
- [Phase 108.5](specs/desktop-workbench/evidence.md#phase-1085-standard-midi-file-import) imports MIDI files independently of live device input. Verify timing, channels, cancellation, generated notes and save/reopen.
- [Phase 109](specs/desktop-workbench/evidence.md#phase-109-disk-export-and-cumulative-authoring) adds generated CSD export and Render to Disk, with cancellation, conflict handling and measured WAV output. Run the [cumulative scenario](electron-parity.md#cumulative-desktop-acceptance) from New Project through instruments, notes, layers and tempo/meter. Exercise undo/redo, save, undo to clean, reopen, play/stop/replay, verify WAV channels, duration, pitches and silence, then cancel a second render.
- [Phase 110](specs/desktop-workbench/evidence.md#phase-110-freeze-and-unfreeze) covers Freeze and Unfreeze. Preserve the authored source and identity through history and XML reload. Protect missing media and failed renders.

### AudioClip workflows

- [Phase 111](specs/desktop-workbench/evidence.md#phase-111-track-media-and-waveforms) adds media selection, missing-file relinking and waveform previews. Keep decoding off the UI thread and reject superseded reads.
- [Phase 112](specs/desktop-workbench/evidence.md#phase-112-track-clip-editing) covers AudioClip creation, placement, trimming and fades through history with waveform-aligned hit tests.
- [Phase 113](specs/desktop-workbench/evidence.md#phase-113-track-clip-speed-and-stretching) adds stretching and duration changes. Verify source offsets and timing on reload and compare rendered audio independently from the waveform.

Before extending scheduled media in Phase 127, compare the full AudioClip editor with Electron. Cover the lower waveform editor and preview, explicit source boundaries, direct BPM and seconds entry, legacy clip calibration, fades and cross-Track moves. Evaluate tempo ramps and larger recordings with measured real output. Keep bulk relinking and copy-on-import distinct from editing a linked recording.

### Score authoring and desktop completion (provisional)

Track direct Score creation, editing and playback separately from library editing and XML coverage. Split these into independently testable changes using the [inventory](electron-parity.md).

- Phase 114 covers Score Object Test, separate audition and Piano Roll local zoom.
- Phase 115 covers Comment, AudioFile and External SoundObjects.
- Phase 116 adds LineObject and ZakLineObject editors.
- Phase 117 adds JMask and TrackerObject editors.
- Phase 118 covers Machine and private sound automation.
- Phase 119 adds Python, JavaScript and Clojure SoundObject editors.
- Phase 120 covers Note Processors.
- Phase 121 covers selection transforms, alignment and conversions.
- Phase 122 covers Markers, Scratch Pad and Undo History.
- Phase 123 covers Audio File Player, File Manager and SoundFont Viewer.
- Phase 124 covers Program Settings, About and Help.
- Phase 125 covers script consoles, Code Repository and Csound utilities.
- Phase 126 covers OSC and MCP.
- Phase 127 expands remaining live engine profiles and scheduled media after relinking, waveform editing, stretching and offline render checks.
- Phase 128 qualifies supported platforms and cumulative desktop workflows. Run physical MIDI, audio, zoom and multi-display checks earlier as hardware permits.

### Engine references

- Extend [shared Score and Clips](../specs/129-shared-score-clips-playback/contracts/engine.md) in separate changes for parameterized scores and mixer bindings, track-free stock Score, prepared media and Track ownership, then Clip launching and handoffs. Prove parked transport, pause, device ownership and performed audio through release. Keep Blue Live and audition decisions separate.
- Extend [live effects](../specs/130-live-mixer-effects/contracts/mixer-revision.md), [Orchestra replacement](../specs/131-dynamic-orchestra-crud/contracts/engine.md) and [routing](../specs/132-dynamic-mixer-routing/contracts/engine.md) beyond the initial Phase 100–102 profiles. An effect needs a qualified insertion site. Replacing an instrument needs a compatible shared session and reserved definitions. Routing needs the mixer contract and its own routing and automation capabilities. Require real audio, rejection and recovery for each.

- For Windows, qualify the engine server over Electron’s loopback TCP transport. Verify startup, stop/replay, process ownership, controls, meters and scheduling. Diagnose unsupported platforms before library discovery. Qualify or distribute a reviewed libzmq build before relaxing the exact 4.3.5 requirement.

### Post-parity — Native Unified Library storage and migrations

Keep Electron and GPUI on the same writable `blue_libraries.sqlite` and profile throughout the transition. This milestone is independent of the broader Node and pnpm decision.

1. Add a read-only `rusqlite` repository in `blue-host` behind the existing [library API](../rust/crates/blue-host/src/libraries.rs) and GPUI worker. Open an Electron-created profile first. Share the [v1 SQL](../packages/blue-app/src/main/unified-library/schema.ts), fixed roots, constraints and indexes. Keep `user_version` at 2 through cutover, including the [Machine metadata migration](../packages/blue-app/src/main/unified-library/migrate-machine-library-metadata.ts), rollback and refusal of foreign or newer databases. Keep SQLite outside portable Rust and WASM.
2. Match the [repository](../packages/blue-app/src/main/unified-library/repository.ts) for writes, XML classification, canonical hashes, search normalization, ordering, optimistic revisions and import audits. Compare live TypeScript fixtures and retain original payload bytes and unsupported entries. Port legacy import, exchange and recovery with the same [startup protocol](../packages/blue-app/src/main/unified-library/startup.ts), `blue-libraries-state.json`, startup lock, lifetime lease, WAL, busy handling and transactions. Verify SQLite backups before recovery.
3. Extend [interoperability tests](../rust/libraries/storage.test.mjs) to run independent Electron → Rust → Electron and Rust → Electron → Rust reads and writes on the same disposable profile. Exercise fresh, v1 and v2 databases, migration rollback, stale edits, concurrent opens and writes, exactly-once import and recovery with active peers. Coordinate subsequent schema changes while both applications can write.
4. Replace the Blue Share service currently dispatched by the [library helper](../rust/libraries/helper.ts). Use controlled fixtures for browsing, preview, import attribution, account isolation, explicit publication and reconciling uncertain writes.
5. Once both services pass, remove the helper and verify packaging and operation without packaged Node. Electron can keep its client.

## Carry forward

- Measure large-project open and save before changing I/O and keep conflict checks at publication. Reconsider Electron archival after feature parity.

- Electron accepts a project containing only project properties and an opcode list. Rust currently requires an arrangement and a Score with a layer group. Check absent versus explicitly empty sections against historical projects and both loaders before changing those diagnostics. The shared UDO study includes an empty arrangement and one Score layer.
- App zoom is implemented. Controlled visible latency, physical keyboard and display checks remain open under `add-app-zoom`. Check active changes before scheduling. See [desktop verification](specs/desktop-workbench/evidence.md).
- Keep [XML round trips](specs/project-xml/evidence.md#bundled-project-inventory), [CSD generation](specs/csd-generation/evidence.md#bundled-project-generation), editing support and real playback separate. A passing import cannot prove the other three.
- Keep external execution and audio explicit. Revisit broader project permissions after the workbench reaches Electron parity. Reassess WASM replay limits with a real consumer. Replacing Electron release jobs requires a separate decision and [distribution review](../LICENSING.md#rust-dependency-and-bundle-review).
- **After Electron feature parity**, revisit removing Node.js and pnpm from desktop development and releases. Evaluate Cargo aliases and a small `xtask` for orchestration, license checks and packaging. Keep CMake and Maven for the engine and Java helper. Try a pinned standalone OpenSpec CLI with Blue’s delivery checks. Verify a clean desktop build, test run and package with Node and pnpm absent. Decide which JavaScript tooling to retain separately for WASM consumers, browser tests, reference comparisons and documentation.
