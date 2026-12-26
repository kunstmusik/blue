# Rust development roadmap

Use [current capabilities](specs/) for behavior, [active changes](changes/) for scope and [delivery](delivery.md) for the workflow. Review this page when a capability lands or priorities change. Keep detailed plans in their changes and verification in capability evidence. The sequence below is provisional and never authorizes edits or commits by itself.

**Migration goal.** A composer can open an existing Electron composition in Rust, continue editing, save, reopen in either application and produce equivalent audio without losing authored data. Keep Electron as the release default until a separate decision.

See [Phases 161–165](#next-acceptance-checks), [parity tracking and CI](#parity-tracking-and-ci-by-phase-165), [provisional Phases 166–180](#provisional-phases-166180) and [parallel platform work](#parallel-platform-work).

## Starting point

Through Phase 65.5, the workbench has separate project sessions, stable placement identities, reversible operations, markers and snap, and GenericScore creation, duplication, removal, movement and resizing. [PatternObject grids](specs/project-editing/evidence.md#phase-24-patternobject-grids) support step painting, row mute, [row text](specs/project-editing/evidence.md#phase-25-pattern-row-text) and [row and grid edits](specs/project-editing/evidence.md#phase-26-pattern-rows-and-dimensions). [Object properties](specs/project-editing/evidence.md#phase-23-score-object-properties) support placed GenericScores, PolyObjects, PatternObjects and PianoRolls, including nested timelines. The piano roll supports [selecting and moving](specs/project-editing/evidence.md#phase-27-piano-roll-note-movement) a note and [resizing either edge](specs/desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing). It also supports [drawing and removing notes](specs/project-editing/evidence.md#phase-29-piano-roll-note-creation-and-removal) with stable runtime keys. [Chord editing](specs/project-editing/evidence.md#phase-30-piano-roll-group-edits) adds rectangle selection, Shift-click, Select All and single-step group moves, trims and removals. The [note clipboard](specs/project-editing/evidence.md#phase-31-piano-roll-clipboard) supports copy, cut and paste across placements in the same project window. The [PianoRoll Properties tab](specs/desktop-workbench/evidence.md#phase-32-piano-roll-properties) edits the instrument, note template, base frequency, pitch method and transposition. [Scale import and reset](specs/project-editing/evidence.md#phase-33-piano-roll-scales) preserve authored note coordinates and keys. [Additional Fields](specs/project-editing/evidence.md#phase-34-piano-roll-field-definitions) supports editing definitions without losing existing values. [Note values and overrides](specs/project-editing/evidence.md#phase-35-piano-roll-note-values) support per-note templates and group field changes. [Snap and ruler controls](specs/desktop-workbench/evidence.md#phase-36-piano-roll-timing) support a per-roll grid and local or inherited ruler rows. [Text editing](specs/project-editing/evidence.md#piano-roll-text-preservation) preserves template separators and legacy field names. [Group edits](specs/project-editing/evidence.md#phase-22-group-edits) support multiple selection, cross-layer moves and a per-window score clipboard. [Layer headers](specs/project-editing/evidence.md#phase-21-layer-controls) support names, colors, mute, solo and row height. See [project editing](specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) and [desktop evidence](specs/desktop-workbench/evidence.md). Electron is still the shipped app and the visual and behavioral reference.

## Piano roll follow-ups

See [Phase 114](specs/desktop-workbench/evidence.md#phase-114-score-preview-and-audition) for separate generated Score inspection, selection playback, held notes and roll magnification. Qualify shared-session handoff, transformed paths and additional editors separately.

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
3. **BSB interface designer.** [Phase 48](specs/project-editing/evidence.md#phase-48-bsb-interface-authoring) supplies typed creation, sizing, movement, scalar properties, grid and guarded removal in project history. [Phase 49](specs/desktop-workbench/evidence.md#phase-49-bsb-design-mode) adds Edit Mode, selection, creation, move, resize, removal, breadcrumbs, scalar properties, grid and keyboard nudging to the performance view. [Phase 50](specs/desktop-workbench/evidence.md#phase-50-bsb-selection-tools) adds marquee and Shift selection, clipboard, alignment, distribution, nested grouping and the font chooser. [Phase 51](specs/desktop-workbench/evidence.md#phase-51-bsb-preset-management) adds capture, update, synchronization, folder management and preset file transfer. Slider bank counts, [dropdown items and line definitions](specs/desktop-workbench/evidence.md#dropdown-items-lines-and-live-bluex7) followed. Preserve IDs and bindings on moves, rekey copies, check names and linked automation and presets, and commit once per gesture. Test cancellation, stale targets and design through performance and reopen on a nested group.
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

Phase 127 compared Electron’s AudioClip editor and delivered a lower waveform, selected Preview and prepared original-speed excerpts. Follow up with editable source boundaries, direct BPM and seconds entry, legacy clip calibration, waveform zoom, in-panel fades and cross-Track moves. Evaluate tempo ramps and larger recordings with measured real output. Keep bulk relinking and copy-on-import distinct from editing a linked recording.

### Phase 113.5 cross-platform physical MIDI input

[Checks and remaining differences](specs/desktop-workbench/evidence.md#phase-1135-native-midi-adapter)

Start after AudioClip stretching and before Phase 114. Keep [Phase 103.5](specs/desktop-workbench/evidence.md#phase-1035-managed-midi-input) as the baseline. Match Electron’s [MIDI Input panel](../packages/blue-app/src/renderer/components/workbench/panels/MidiInputPanel.tsx) and [permissions](../packages/blue-app/src/main/midi-permission.ts). Deliver the following in independently reviewed changes.

An isolated API probe using midir 0.11.2 (MIT) compiled on Apple Silicon with Rust 1.91.0, with the feature on and off. Target dependency trees selected CoreMIDI on macOS, ALSA on Linux and Windows bindings on Windows. No devices were opened. The integrated host and its tests now type-check on both targets. Native test runs and device qualification remain open. The [ALSA backend](https://github.com/Boddlnagg/midir/blob/be0ece30b93568ce8632c6dd1f6d4a68d7e6dd27/src/backend/alsa/mod.rs#L830-L869) logs input overruns and consumes unsubscribe events internally. A bounded Blue queue cannot detect those losses. Supplement or replace that backend if it cannot report loss independently of incoming notes.

1. Evaluate [midir 0.11.2](https://docs.rs/midir/0.11.2/midir/struct.MidiInput.html) as the preferred device API behind an optional `physical-midi` feature in `blue-host`. Limit the adapter to enumeration, connecting, bounded message delivery, loss detection and teardown. Keep ALSA out of unrelated builds, device APIs out of WASM, mapping and tuning in `blue-data`, and session and voice ownership in GPUI with managed Project Audio. Retain the existing macOS backend until the physical comparison below passes.
2. Discover only on explicit Scan. Treat [port IDs](https://docs.rs/midir/0.11.2/midir/struct.MidiInputPort.html#method.id) as opaque and names as labels. Distinguish permission denial and incomplete enumeration from an empty list. Use short disambiguators for same-name inputs without exposing raw interface paths. Reject missing or ambiguous identity, revalidate on connect and fence every scan and connection by generation. Never resume on name, list index or reused ID. Check loss notifications on each backend. Polling alone can miss removal and reinsertion between scans. Where necessary add a narrow native removal observer. Require explicit reconnection after loss.
3. Test denial, empty lists, cancelled or superseded scans, delayed connection, duplicate names, rapid same-ID replug within 100 ms, repeated notes, driver overrun, Blue queue overflow and late callbacks using a simulated source. Disconnect, cancellation, panic, document or run replacement and frame closure must revoke stale input and release held voices even if device teardown blocks. Verify a new session cannot inherit queued input.
4. Qualify feature-on and feature-off builds and tests in Linux and Windows CI alongside macOS. Check the ALSA development and runtime requirements, Windows backend, both Cargo graphs, licenses, notices and staged packages. Track [Windows managed engine transport](#engine-references) separately. Device enumeration and Windows [managed transport](../rust/crates/blue-host/src/engine.rs) are separate. Qualify end-to-end playback, loss notification and recovery on hardware.
5. Record physical hardware qualification separately for each OS. On macOS compare the existing and candidate backends on the same controller, project, tuning, mapping and audio run. Verify latency, attack, velocity, release, panic, focus loss, panel hiding, unplug while held, rapid replug, explicit reconnect and stop/replay with measured audio. Keep an adapter disabled until backend-level checks prove release on driver loss and queue overflow, including with no further MIDI traffic. Retire handwritten CoreMIDI only after this gate passes. Keep untested platforms and device/driver combinations explicit.

### Score authoring and desktop completion (provisional)

Track direct Score creation, editing and playback separately from library editing and XML coverage. Split these into independently testable changes using the [inventory](electron-parity.md).

- [Phase 114](specs/desktop-workbench/evidence.md#phase-114-score-preview-and-audition) covers Score Object Test, separate audition and Piano Roll local zoom.
- [Phase 115](specs/desktop-workbench/evidence.md#phase-115-basic-sound-objects) covers Comment, AudioFile and External SoundObjects.
- [Phase 116](specs/desktop-workbench/evidence.md#phase-116-score-lines) adds LineObject and ZakLineObject editors.
- [Phase 117](specs/desktop-workbench/evidence.md#phase-117-jmask-and-tracker) adds JMask and TrackerObject editors.
- [Phase 118](specs/desktop-workbench/evidence.md#phase-118-machine-and-private-automation) covers Machine and private sound automation.
- [Phase 119](specs/desktop-workbench/evidence.md#phase-119-scripted-soundobjects) adds Python, JavaScript and Clojure SoundObject editors.
- [Phase 120](specs/desktop-workbench/evidence.md#phase-120-note-processors) covers Note Processors.
- [Phase 121](specs/desktop-workbench/evidence.md#phase-121-score-selection-transforms) covers selection transforms, alignment and conversions.
- [Phase 121.5](specs/desktop-workbench/evidence.md#phase-1215-workspace-cleanup) retires the prototype Project details and Syntax panels and preserves saved workspaces.
- [Phase 122](specs/desktop-workbench/evidence.md#phase-122-project-utility-panels) covers Markers, Scratch Pad and Undo History.
- [Phase 123](specs/desktop-workbench/evidence.md#phase-123-media-utility-panels) covers Audio File Player, File Manager and SoundFont Viewer.
- [Phase 124](specs/desktop-workbench/evidence.md#phase-124-settings-and-help) covers Program Settings, About and Help.
- [Phase 125](specs/desktop-workbench/evidence.md#phase-125-code-utilities) covers script consoles, Code Repository and Csound utilities.
- [Phase 126](specs/desktop-workbench/evidence.md#phase-126-local-controls) covers OSC and MCP.
- [Phase 127](specs/desktop-workbench/evidence.md#phase-127-track-clip-preview-and-scheduled-excerpts) adds selected Track clip preview and scheduled original-speed excerpts. Multiple readers, scheduled stretching and live source replacement remain open.
- [Phase 128](specs/desktop-workbench/evidence.md#phase-128-desktop-qualification) adds a desktop build and headless test matrix and verifies metered replay and rendering on macOS. Confirm Linux and Windows results on native runners. Physical MIDI, audio, zoom and multi-display checks remain open.

### Engine references

- Extend [shared Score and Clips](../specs/129-shared-score-clips-playback/contracts/engine.md) in separate changes for parameterized scores and mixer bindings, track-free stock Score, prepared media and Track ownership, then Clip launching and handoffs. Prove parked transport, pause, device ownership and performed audio through release. Keep Blue Live and audition decisions separate.
- Extend [live effects](../specs/130-live-mixer-effects/contracts/mixer-revision.md), [Orchestra replacement](../specs/131-dynamic-orchestra-crud/contracts/engine.md) and [routing](../specs/132-dynamic-mixer-routing/contracts/engine.md) beyond the initial Phase 100–102 profiles. An effect needs a qualified insertion site. Replacing an instrument needs a compatible shared session and reserved definitions. Routing needs the mixer contract and its own routing and automation capabilities. Require real audio, rejection and recovery for each.

- For Windows, qualify the engine server over Electron’s loopback TCP transport. Verify startup, stop/replay, process ownership, controls, meters and scheduling. Preserve early platform diagnostics before library discovery. Qualify or distribute a reviewed libzmq build before relaxing the exact 4.3.5 requirement.

## After Phase 128

The initial sequence paired Phase 128.5 and everyday composition in 129–134 with [platform qualification](#parallel-platform-work). At `e54ee28da`, the [Electron inventory](electron-parity.md) covers 26 matching panel IDs and 14 direct Score creation choices. Counting rows with an exact status cell gives 111 with **Partial** and 11 with **Open**. A row can describe several capabilities. Use these counts to find missing workflows, never as a completion percentage.

### Feature completion standard

Use Electron's entry point and behavior for each workflow. Assess creation and editing, XML persistence and migration, undo/redo and cancellation, CSD generation, playback, offline rendering, visual and keyboard behavior, and platform support independently. Record each outcome in the [inventory](electron-parity.md) and the relevant [capability evidence](specs/) as work lands.

- **Verified** requires linked results with revision, input, platform and observed behavior. Use the inventory’s Verified cell for the specific observed case.
- **Intentionally different** explains the user-visible difference and rationale.
- **Deferred** records the reason and a named follow-up.
- **Missing** identifies an applicable Electron behavior known to be absent.
- **Unverified** records what still needs observation and how to check it.
- **Not applicable** identifies a dimension the workflow does not use.

Keep partial, unknown and open cells visible until the applicable cases have a disposition. Separate builds, simulated interaction, physical devices, captured signal and audible results. A registered panel or a committed phase establishes only the scope it actually exercises.

Treat each numbered phase as a scheduling group. Each letter below calls for a separate [OpenSpec change](delivery.md) with its own scenarios, review and evidence. Deliver and verify one independently usable slice at a time. Split further by object family, host or platform when validation differs. Keep later work provisional until the preceding evidence and any required decisions are available.

### Phase 128.5 — Engineering stabilization

[Results and ownership review](specs/desktop-workbench/evidence.md#phase-1285-engineering-stabilization)

- **A.** Reuse the OSC receive buffer. Compare short, full and successive packets, malformed inputs and stop/restart with existing handling.
- **B.** Measure MCP request and shutdown responsiveness with a stalled client and a second caller. Add concurrency only if measurements warrant it, with bounded work and cancellation tests.
- **C.** Name remaining timeline colors by role. Check matched captures for unchanged rendering.
- **D.** Review Workbench ownership and domain grouping of `EditError`. Preserve public APIs. Change a boundary only for a demonstrated problem, independent of file size. Leave MIDI epoch wrap low priority while zero safely ends observation.

### Compatibility and everyday composition

- **[Phase 129](specs/desktop-workbench/evidence.md#phase-129-project-compatibility).** A. Extend the per-project inventory by original digest and path, preserving the [host-free generation manifest](../rust/parity/generation-manifest.json). Record XML load and canonical reload separately from realtime and disk CSD. B. Measure explicitly authorized Java-backed generation on reviewed cases and record subsequent blockers. C. Record desktop compile and playback separately from verified offline audio. D. Run the [cumulative scenario](electron-parity.md#cumulative-desktop-acceptance) through matched Electron and GPUI interactions including undo to clean, reopen, replay, WAV analysis and cancellation.
  - The baseline is 134 paths, 77 distinct originals loaded and 27 host-free successes. First diagnostics for the other 50 are 31 PythonObject, four Python Machine, two PythonProcessor, four ClojureObject and nine External. The 41 Python/Clojure cases are candidates for investigation. Use controlled fixtures and only specifically reviewed, authorized executions. Keep Java and local audio grants independent and scoped to the project under [Principle IV](constitution.md#iv-host-owned-external-runtimes-and-engine-isolation). Mark stages without authorization as unrun. Routine scans must never execute arbitrary bundled scripts.
- **[Phase 130](specs/desktop-workbench/evidence.md#phase-130-desktop-commands).** A. Compare Generate CSD to Screen with the disk profile. B. Add Render and Play and Render and Open with successful completion, failure and cancellation checks. C. Verify an independent follow-on-start preference across sessions. D. Verify Tools → Effects Library opens and focuses the intended editor.
- **[Phase 131](specs/desktop-workbench/evidence.md#phase-131-zak-lines).** A. Compare ZakLineObject CSD, clipping and timing with Electron on native Rust and WASM. B. Verify audition against the generated events and engine output.
- **[Phase 132](specs/desktop-workbench/evidence.md#phase-132-java-score-preview).** A. Verify initialization, isolation, lifecycle and reset of the authorized Python and Clojure interpreters. B. Exercise SoundObject Test separately for each language, including failures and recovery.
- **[Phase 133](specs/desktop-workbench/evidence.md#phase-133-isolated-javascript).** The owner authorized a narrow [Principle IV](constitution.md#iv-host-owned-external-runtimes-and-engine-isolation) amendment. Trusted projects can use --javascript for SoundObject Test, instrument and score generation and an independent console with reset. Keep External commands deferred to a separate permissions decision.
- **[Phase 134](specs/desktop-workbench/evidence.md#phase-134-selection-preview-and-audition).** A. Complete Score Object Test coverage by family and check transformed ancestors. B. Verify audition and shared playback handoff, including stop, interruption and release. Keep blocked runtimes visible.

### Musical editors

- **[Phase 135](specs/desktop-workbench/evidence.md#phase-135-jmask-parameters).** A. Match JMask generators and masks. B. Verify quantizers and accumulators against generated events. C. Exercise controls, persistence and undo.
- **[Phase 136](specs/desktop-workbench/evidence.md#phase-136-tracker-columns-and-keyboard).** A. Match Tracker column editing and persistence. B. Verify keyboard editing and octave shortcuts. C. Compare generated notes and playback.
- **[Phase 137](specs/desktop-workbench/evidence.md#phase-137-machine-editing).** A. Complete Machine BSB interface and preset recall. B. Check private UDO scope. C. Verify automation gestures and cancellation. D. Compare Machine Test output.
- **[Phase 138](specs/desktop-workbench/evidence.md#phase-138-note-processors).** A. Cover Note Processor parameters and presets by family. B. Verify execution, order and scope at each supported attachment point.
- **[Phase 139](specs/desktop-workbench/evidence.md#phase-139-score-selection-and-transfer).** A. Verify cross-family Score transforms and objective duration. B. Check Machine conversion. C. Exercise replacement and clipboard operations with identity and reference restoration.
- **[Phase 140](specs/desktop-workbench/evidence.md#phase-140-orchestra-and-udo-authoring).** A. Close Orchestra and arrangement gaps. B. Verify UDO authoring and dependencies. C. Qualify each specialized instrument editor separately. D. Test library transfer, collision and rollback.
- **[Phase 141](specs/desktop-workbench/evidence.md#phase-141-bsb-geometry-and-performance).** A. Compare configured and rendered widget dimensions, nested BSBGroup child-derived minimums and padding. B. Check native font metrics and hit testing across platforms and zoom. C. Verify designer gestures and performance controls. D. Check preset recall and generated parameter values.
- **[Phase 142](specs/desktop-workbench/evidence.md#phase-142-csound-editor-commands).** A. Match Csound completion and contextual help. B. Exercise snippets and keyboard behavior. C. Verify Evaluate Code within approved runtime boundaries, including errors and cancellation.

### Audio and performance

- **[Phase 143](specs/desktop-workbench/evidence.md#phase-143-project-audio-repair-and-import).** A. Verify Missing Audio Assets batch repair and unresolved files. B. Exercise copy-on-import, collisions and media management across reopen.
- **[Phase 144](specs/desktop-workbench/evidence.md#phase-144-audioclip-timing-and-placement).** A. Check AudioClip source bounds and waveform zoom. B. Verify direct BPM and seconds entry with legacy calibration. C. Test fades and cross-Track moves with undo and audio comparison.
- **[Phase 145](specs/host-execution/evidence.md#phase-145-scheduled-track-media).** A. Compare scheduled stretching to offline output. B. Verify variable tempo and ramps. C. Test concurrent readers. D. Replace sources with stale-reader and teardown checks.
- **[Phase 146](specs/desktop-workbench/evidence.md#phase-146-batch-freeze-and-unfreeze).** A. Exercise batch Freeze/Unfreeze and restoration. B. Verify render failure, partial completion, cancellation and file cleanup.
- **[Phase 147](specs/desktop-workbench/evidence.md#phase-147-midi-stream-import).** A. Match MIDI file import mapping and templates per stream. B. Check trim, grouping, resulting notes and undo.
- **[Phase 148](specs/desktop-workbench/evidence.md#phase-148-focused-input-and-live-space).** A. Verify Virtual Keyboard focus and note release. B. Complete Blue Live editing. C. Test scene transfers. D. Check live evaluation in the intended session.
- **[Phase 149](specs/host-execution/evidence.md#phase-149-live-mixer-and-instrument-revisions).** Separate A. live effects, B. non-Generic instrument replacement, C. sends, D. routing and E. parameterized playback. Require real audio, rejection and recovery for each [engine capability](#engine-references).
- **[Phase 150](specs/desktop-workbench/evidence.md#phase-150-shared-score-and-clips-transport).** A. Verify shared Score/Clips transport ownership and handoff. B. Exercise visible pause and resume. C. Verify saved-loop joins and performed audio through release.
- **Play with Project Audio for every project.** Many projects cannot share Project Audio, so Play has to turn it off and live MIDI input ends. The project owner considers this poor to use (2026-12-24). Without clips, sharing needs one simple enabled instrument, one tempo, a dry mixer and no automation, project opcodes or Global Orchestra code. With clips, tempo changes, Machines, audio, Score automation and Score note processors are refused. A. List each limit in the [scheduled](../rust/crates/blue-data/src/project/csd/playback/runtime/scheduled.rs) and [clips](../rust/crates/blue-data/src/project/csd/playback/runtime/launcher.rs) preparation and compare it with Electron. B. Use the wider clips preparation for projects without clips. C. Add automation, tempo changes, Score processors, Track audio and Machines, each with real-engine tests. D. Let the Score take edits in a running session, as clips do. E. Keep live input on where a Score still needs ordinary Play, or say so before it is turned off.

### Desktop completion

- **[Phase 151](specs/desktop-workbench/evidence.md#phase-151-realtime-settings-and-device-choices).** A. Match remaining Program Settings and persistence. B. Verify audio device and driver selection. C. Check MIDI preferences and reconnect. D. Validate utility paths and missing tools.
- **[Phase 152](specs/desktop-workbench/evidence.md#phase-152-specialized-library-editing).** A. Complete library editing per specialized resource. B. Check exchange against Electron. C. Verify recovery with concurrent users of the shared database.
- **[Phase 153](specs/desktop-workbench/evidence.md#phase-153-code-repository-migration-and-exchange).** A. Test Code Repository legacy migration. B. Compare XML exchange. C. Verify selected text and insertion. D. Exercise recovery without losing concurrent edits.
- **[Phase 154](specs/desktop-workbench/evidence.md#phase-154-blue-share-account-isolation).** A. Verify Blue Share account lifecycle and isolation with controlled fixtures. B. Qualify production behavior separately with explicit authorization for external actions.
- **[Phase 155](specs/desktop-workbench/evidence.md#phase-155-local-control-and-score-inspection).** A. Compare OSC behavior. B. Verify MCP coverage and lifecycle. Keep writes and execution subject to a separate decision.
- **[Phase 156](specs/desktop-workbench/evidence.md#phase-156-project-menus-and-shortcuts).** A. Compare matched Electron and GPUI captures at ordinary and constrained sizes and zoom. B. Check menus, shortcuts and focus across frames. C. Repeat complete workflows with the same inputs.
- **[Phase 157](specs/rust-development/evidence.md#phase-157-desktop-migration-assessment).** A. Reconcile per-project outcomes, inventory dispositions and platform evidence. B. Review migration readiness, release risks and rollback. Keep release defaults unchanged pending a separate decision. Preserve the [post-parity sequence](#post-parity--native-unified-library-storage-and-migrations) and defer broader tooling and archival decisions.

### After the migration review

Keep the [workflow inventory](electron-parity.md) and [platform results](specs/rust-development/platforms.md) current. Run `node scripts/check-electron-parity.mjs` to identify unresolved cells. Prioritize workflows that turn a saved edit into a verifiable sound. Keep each slice independently reviewable.

- **[Phase 158](specs/desktop-workbench/evidence.md#phase-158-snippet-destination-and-draft-protection).** Capture selected code in a dedicated Add to Code Repository form. Choose a destination and preserve drafts through conflicts and frame closure.
- **[Phase 159](specs/desktop-workbench/evidence.md#phase-159-ftable-clipboard-and-reopen).** Match FTable Converter clipboard and reopen behavior. Check BOM, newline variants, validation and separate windows.
- **[Phase 160](specs/desktop-workbench/evidence.md#phase-160-library-instrument-render).** Trace a disposable Unified Libraries instrument through transfer to a project, undo, save, reload, CSD and offline audio. Keep library persistence distinct from project history.

### Next acceptance checks

- **[Phase 161](specs/desktop-workbench/evidence.md#phase-161-structured-library-round-trip). Structured library round trip.** Extend [the GenericInstrument render](specs/desktop-workbench/evidence.md#phase-160-library-instrument-render) to a BlueSynthBuilder instrument with nested groups, presets and embedded UDOs. Paste two same-name copies. Check that each binding resolves to its own parameter, preset recall affects only its owner and UDO references survive undo, redo and save/reload. Exercise recovery after an interrupted transfer. Reopen in both applications and verify the expected sound in offline PCM while the library original stays unchanged.
- **[Phase 162](specs/desktop-workbench/evidence.md#phase-162-score-and-dock-defaults). Score and dock defaults.** Repeat [the Phase 156 study](specs/desktop-workbench/evidence.md#phase-156-project-menus-and-shortcuts) with matched Electron and GPUI captures at normal and constrained sizes and multiple zoom levels. Compare fresh and restored layouts, layer header heights, beat spacing, transport alignment, menu reachability and keyboard navigation. Test saved layout migration independently from visual fixes.
- **[Phase 163](specs/desktop-workbench/evidence.md#phase-163-jmask-table-graph). JMask.** Complete table and graph gestures, including cancellation, undo and save/reopen. Use controlled draws to compare random consumption and Heap order independently against Electron before and after reload.
- **[Phase 164](specs/host-execution/evidence.md#phase-164-scheduled-media-variations). Scheduled media.** Compare overlapping sources under small tempo changes and ramps with measured offline PCM. Replace a source during playback, cancel preparation and verify stale readers cannot publish. Check teardown and replay before expanding supported profiles.
- **[Phase 165](specs/rust-development/evidence.md#phase-165-compatibility-audit-and-ci). Compatibility review.** Record observed outcomes and link evidence for every bundled project and workflow. For each unresolved dimension, identify the blocker for failures or the reason a check remains unrun, then name the next check. Record original and canonical XML, host-free generation, authorized host generation, desktop compilation, playback and offline audio independently. Preserve the [per-project regression manifest](specs/csd-generation/evidence.md#bundled-project-generation) and case-specific script grants.

The [Phase 210 bundled project audit](specs/rust-development/bundled-project-compatibility.md) records the current per-project results. At `0f818fc16`, all 77 distinct originals across 134 paths loaded. Of those originals, 27 generated both CSD profiles without a host. [Three reviewed Java cases](specs/host-execution/evidence.md#phase-129-project-compatibility) generated both profiles. The other 38 Java candidates (41 total) were unrun. Nine more projects had an External first diagnostic and remain deferred. A first diagnostic can hide further blockers.

### Parity tracking and CI by Phase 165

At `b1224fa29`, the [inventory](electron-parity.md) had an unresolved dimension in all 69 workflow rows and all 50 matrix rows. All 50 UI/keys cells and the [cumulative scenario](electron-parity.md#cumulative-desktop-acceptance) were Partial. Counting only the two Open entries misses both incomplete implementations and gaps in verification.

1. The existing governance suite tests the checker, and [Rust CI](../.github/workflows/desktop-checks.yml) checks dispositions and links in the committed inventory. Invalid records fail while documented gaps remain visible.
2. Use the [completion standard](#feature-completion-standard) when updating a cell. As demonstrations land, split mixed cases into scoped observations with evidence and name outstanding checks. Track release blockers, builds, simulated interactions, physical hardware, captured audio and listening checks separately.

### Provisional phases 166–180

Use the Phase 165 findings to set priorities. Before expanding the Workbench, review ownership of affected state, workers and teardown. Split independently testable work into separate OpenSpec changes.

#### Composing and exchanging projects

- **[Phase 166](specs/desktop-workbench/evidence.md#phase-166-score-object-xml-export-and-compound-meter). Score authoring.** Single-object XML export and mixed-meter snap regressions. Host-assisted PolyObject duration and additional transform and timing workflows remain open.
- **[Phase 167](specs/project-editing/evidence.md#phase-167-bsb-bank-sizing). BSB controls and geometry.** Reversible horizontal and vertical slider-bank counts. [Dropdown items and lines](specs/desktop-workbench/evidence.md#dropdown-items-lines-and-live-bluex7) are editable. The XY Controller has the same property fields as Electron. Native font, group, zoom and hit testing comparisons remain open.
- **[Phase 168](specs/desktop-workbench/evidence.md#phase-168-detached-bluex7-library-metadata). Specialized library editors.** Detached BlueX7 voice metadata and same-name isolation. Full voice editing, structured SoundObjects, effects and embedded UDOs remain open.
- **[Phase 169](specs/desktop-workbench/evidence.md#phase-169-waveform-source-trim-and-stored-audio-repair). Audio editing.** Source ruler units, bounded waveform trim and Frozen and project-library asset repair. Physical single-frame control, legacy looping handles and repaired audio output qualification remain open. [Waveform alignment](specs/desktop-workbench/evidence.md#audioclip-waveform-alignment) adds matched duration framing, density and ruler checks.
- **[Phase 170](specs/host-execution/evidence.md#phase-170-managed-aiff-disk-render). Rendering.** AIFF through managed disk rendering. [Disk render formats](specs/host-execution/evidence.md#disk-render-formats-and-argument-planning) add the remaining Electron formats, advanced options, the complete override and the Render and Open command. Additional Freeze progress and object families remain open.

#### Live performance and desktop workflows

- **[Phase 171](specs/desktop-workbench/evidence.md#phase-171-selected-clip-playback-check). Clips.** Standalone scene or cell check against the supported native launcher. Expanded editors, media, and parameterized graphs remain open.
- **[Phase 172](specs/desktop-workbench/evidence.md#phase-172-inline-live-script-source). Blue Live.** Source-only editing of scripted cells and scoped history. Broader Track-owned voices and managed triggering remain open.
- **[Phase 173](specs/host-execution/evidence.md#phase-173-live-balance-output). Live mixer and Orchestra.** Real PCM verifies ordinary Balance pan and replay. Other live modes, sends, replacements, parameterized effects and routing remain open. [Shared Scores](specs/desktop-workbench/evidence.md#mixer-controls-on-shared-scores) now own gates, levels and pan for one dry strip and for dry Track mixers. Live inserts and routing on shared sessions, project automation, several instruments, and Stock and Clips playback with a mixer remain open.
- **[Phase 174](specs/desktop-workbench/evidence.md#phase-174-midi-import-default). Program Settings.** Persisted MIDI import group default with per-dialog override. Audio input, driver options, utility paths and device qualification remain open.
- **[Phase 175](specs/desktop-workbench/evidence.md#phase-175-live-code-repository). Editor integrations.** Code Repository capture and guarded insertion in Live Code. Further editor destinations, contextual help and evaluation checks remain open.
- **[Phase 176](specs/desktop-workbench/evidence.md#phase-176-file-manager-soundfont-drag). Utility panels.** File Manager SF2 drag into SoundFont Viewer. Track drops, broader formats and keyboard navigation qualification remain open.
- **[Phase 177](specs/desktop-workbench/evidence.md#phase-177-competing-project-saves). Project lifecycle.** Two-window disk conflict and Save As recovery covered. Recent menu, assets, examples and broader shutdown qualification remain open.

#### Desktop qualification

- **[Phase 178. Visual and interaction audit.](specs/desktop-workbench/evidence.md#phase-178-desktop-visual-and-workflow-audit)** Captured all 26 panels and Welcome at normal and constrained zoom. A GPUI regression covers a simple composition from Welcome through reopen, replay and measured WAV. Continue the matched cumulative workflow for expanded authoring and cancellation, and qualify native menus, shortcuts, dialogs, docking and zoom.
- **[Phase 179. Performance and long sessions.](specs/rust-development/evidence.md#phase-179-portable-model-measurements-and-retirement)** Recorded opt-in native Rust and live TypeScript XML and CSD timings, plus deterministic console retirement and native zoom restart checks. Measure matched desktop startup, memory, timeline and dense editor latency, history growth, compile-to-audio, stop/replay, live controls, render throughput and cancellation. Check long-session worker exit and resource retention. Revisit structural sharing only where measurements justify it.
- **[Phase 180. Migration decision review.](specs/rust-development/migration-readiness.md)** Electron remains the release default. Keep the composition round trip, physical and platform release blockers, rollback and candidate qualification visible. Release selection and Electron archival require separate decisions. External command permissions beyond the approved Render and Open command, MCP writes and runtime tools, and production Blue Share authorization each require separate approval.

### Canonical Rust design and follow-on work

Use the [Blue design system](../DESIGN.md#gpui-ports) and [typography guide](../docs/typography.md). Rust owns the desktop design. Keep Electron as the visual reference. The release decision remains separate.

- **181** Establish contributor and OpenSpec rules for sizing, typography, layout and documented differences.
- **182** Implement semantic type roles, line heights, weights and automated regression checks.
- **183** Standardize control styles, spacing, menus, tabs and split affordances.
- **184** Align workbench, docking, transport and Score geometry using matched views.
- **185** Audit all panel routes and editors, correct discrepancies and verify authored BSB geometry.
- **186** Make visual and accessibility regression checks repeatable. Keep physical qualification separate.

Continue by workflow depth in this order. Use separate changes with concrete examples and record dispositions in the [inventory](electron-parity.md).

1. Editor depth — specialized instrument, BSB, JMask, Tracker and Machine editing.
2. Live playback and media — controls, scheduling, Clips, source editing and device behavior.
3. Composition compatibility — open, edit, save, interchange, replay and compare audio with per-project grants.
4. Desktop polish — keyboard, focus, menus, docking, layout and accessibility.
5. Reliability and performance — recovery, session retirement and measured large-project responsiveness.

### Delivered slices and validation

[Desktop evidence](specs/desktop-workbench/evidence.md) records the Phase 181–186 design rules, typography, shared controls, layout, authored BSB checks and repeatable panel captures. Phases 187–191 covered BlueX7 bank navigation, Audio File Player controls, the tuning regression, Output and save recovery. These are individual checks within the five ongoing priorities above.

Phases 192–193 address hosted desktop failures and [downloadable test installers](../apps/blue-gpui/packaging/README.md). Keep tagged release selection, signing and real-device qualification separate. Record actual runner results in [platforms](specs/rust-development/platforms.md).

### Score interaction and authoring

- **[194. Hover tab close](specs/desktop-workbench/evidence.md#phase-194--close-a-tab-on-hover).** Show × on hover, close on click without shifting tab labels or bypassing protected-pane policy. Physical pointer and accessibility checks remain open.
- **[195. Compact in-window menu layout](specs/desktop-workbench/evidence.md#phase-195--constrained-in-window-menu-layout).** Preserve transport and Score targets in short windows. Track actual Linux and Windows results separately from the macOS simulation.
- **[196. Simplify Score navigation](specs/desktop-workbench/evidence.md#phase-196-score-navigation)** (`simplify-score-toolbar`). Combine Root and its disclosure, remove the inline zoom stepper and expose Score Manager through a labeled gear. Verify pointer-anchored Alt+wheel independently of app zoom. Keep Ctrl/pinch and persistence open for 213.
- **[197. Direct layer creation](specs/desktop-workbench/evidence.md#phase-197-group-spacers-and-processor-targeting)** (`add-score-layers-from-group-spacers`). Double-click the editable group spacer to append a layer. Keep layer and group processor targets distinct and preserve protected layouts.
- **[198. Header selection and push](specs/desktop-workbench/evidence.md#phase-198-layer-selection-and-pushes)** (`select-and-push-score-layers`). Select and extend contiguous rows, then push one sibling position with Alt+Up/Down in a top-level group. Verify internal order, history and boundaries. Whole Track header MIDI focus and running code replacement have separate acceptance in 202 and 206.
- **199. Layer and group commands.** First [context commands](specs/desktop-workbench/evidence.md#phase-199a-layer-context-commands) for insertion above and below, movement, empty groups, nested PolyObject layers and confirmed, reference-safe removal. Then [height changes](specs/desktop-workbench/evidence.md#phase-199b-layer-heights) for a row, selection or group, default and custom heights and cancellable resize. Exercise fixed Pattern rows, dependent Tracks and stale menus.
- **200. [Select objects by row or beat](specs/desktop-workbench/evidence.md#phase-200-select-objects-by-row-or-beat).** Use the current Score container and inclusive end/start boundaries on Sound and Track canvases. Test interleaved clips, empty nested views and independent header selection.
- **201. Pattern Layer Groups.** [Paint and erase cells](specs/desktop-workbench/evidence.md#phase-201a-pattern-layer-group-painting), then [transfer cells](specs/desktop-workbench/evidence.md#phase-201b-pattern-cell-clipboard) with an independent pattern clipboard. Verify source identity, gesture cancellation, XML and generated timing separately from the PatternObject editor in Phases 24–26.

### Provisional sequence after Score authoring

Recheck the [Electron workflow inventory](electron-parity.md) and active changes before opening each slice. Split distinct capabilities into reviewable changes. Preserve earlier evidence and document remaining limits independently of implementation.

#### Editor depth

- **202. Track and specialized editors.** Start with [202a PatternObject row sources](specs/desktop-workbench/evidence.md#phase-202a-pattern-row-sources) and [202b Frozen wrapper color](specs/desktop-workbench/evidence.md#phase-202b-frozen-wrapper-color). Build on the [Track instrument window](specs/desktop-workbench/evidence.md#track-instrument-menu-and-editor) for [202c header MIDI focus](specs/desktop-workbench/evidence.md#phase-202c-track-header-midi-focus) and [202d replacement in detached editors](specs/desktop-workbench/evidence.md#phase-202d-detached-track-replacement). Check held notes, button isolation, pending edits, same-name replacements, undo and reopen.
- **203. BSB and BlueX7.** Check nested layout, native fonts, physical input, zoom and preset recall in [203a bank hit testing](specs/desktop-workbench/evidence.md#phase-203a-nested-bsb-banks). Verify [203b automated BlueX7 readback](specs/desktop-workbench/evidence.md#phase-203b-automated-bluex7-readback) from the running engine separately from held-note edits.
- **204. JMask and Tracker.** Compare [204a JMask graph coordinates](specs/desktop-workbench/evidence.md#phase-204a-jmask-graph-coordinates) and distinguish unseeded draw order from the controlled comparisons in Phase 163. Exercise [204b Tracker note entry](specs/desktop-workbench/evidence.md#phase-204b-tracker-note-layouts) across keyboard layouts beyond Phase 136.
- **205. Machine.** Review private automation lane evidence, then verify [205a Both output under repetition](specs/csd-generation/evidence.md#phase-205a-repeated-both-machines) and [205b controlled Pattern sources](specs/csd-generation/evidence.md#phase-205b-pattern-machine-sources). Preserve Machine Test and ordinary Play behavior. Distinguish compiled occurrences from live editor ownership.

#### Live playback and media

- **206. Track Apply to Audio.** Compare the [detached Electron workflow](../packages/blue-app/src/renderer/browser/track-instrument-apply.browser.test.tsx) with [206 Track Apply to Audio](specs/desktop-workbench/evidence.md#phase-206-track-apply-to-audio) for one GenericInstrument Track. Verify sounding changes, held notes, rejected code, recovery and stale replies after removal or replay. Preserve next-Play behavior for unsupported passes.
- **207. Mixer and Orchestra.** Start with [207a live pre-fader Sends](specs/host-execution/evidence.md#phase-207a-live-pre-fader-sends). Qualify parameterized inserts, Pre effects and additional replacement types separately with measured audio, rejection and recovery. Distinguish ordinary Balance from other pan modes and shared playback.
- **208. Clips and live performance.** Verify [208a Score Machine clips](specs/desktop-workbench/evidence.md#phase-208a-literal-machine-clips) through launch and refresh on repeat. Start audio with [208b one Original audio bin](specs/desktop-workbench/evidence.md#phase-208b-audio-bin-launch) before loop refresh or mixed graphs. Check editor handoff, Stock control limits, shared transport and stop/replay under active edits. Keep private Machine voices separate.
- **209. Audio editing and scheduling.** Verify pointer handles and physical nudges in [209a waveform boundary keys](specs/desktop-workbench/evidence.md#phase-209a-waveform-boundary-keys). Compare [209b concurrent prepared stretch](specs/host-execution/evidence.md#phase-209b-concurrent-prepared-stretch) across Tracks with offline PCM. Check ramp refusals and stale readers after replacement or cancellation. Preserve the selected attack without wrapping the opposite edge in [209c Sync attack](specs/csd-generation/evidence.md#phase-209c-sync-attack). Establish a separate variable-tempo offline reference before qualifying Sync and Re-Pitch across ramps.

#### Composition compatibility

- **209d. Release blocker [#770](https://github.com/kunstmusik/blue/issues/770).** Restore [legacy Audio Layer Groups](specs/project-xml/evidence.md#phase-209d-legacy-audio-layers). Verify the original through canonical reload without executing it.

- **209e. [Java BSB point order](specs/project-xml/evidence.md#phase-209e-java-envelope-order).** Retain signed segments with a warning. Keep edits, presets and clipboard validation strict.

- **210. Project inventory.** Refresh the 77-original, 134-path XML and generation checks. Keep host-free digests stable. Record each remaining host blocker, unrun case and next authorized check. Never execute bundled scripts through an inventory scan. See [210 Digest-matched project evidence](specs/rust-development/evidence.md#phase-210-bundled-project-evidence).

- **210b. [Project loading and migration audit](specs/project-xml/migration-audit.md#audit-disposition).** Gate release on the [Java and TypeScript migration crosswalk](specs/project-xml/migration-audit.md), historical regressions and reviewed fixes beyond the bundled corpus.

- **210c–e. Migration fixes.** Verify [project upgrades](specs/project-xml/evidence.md#phase-210c-project-upgrades), [reusable resource aliases](specs/project-xml/evidence.md#phase-210d-resource-aliases) and [processor payloads](specs/project-xml/evidence.md#phase-210e-processor-payloads) independently.

- **210f. [Historical library references](specs/project-xml/evidence.md#phase-210f-source-identities).** Reject stale references before assigning new IDs. Check mixed library ordinals and combined upgrade boundaries.

- **210g. [Combined migrations](specs/project-xml/evidence.md#phase-210g-combined-migrations).** Exercise both root orders, recovery and the original #770 digest.

- **210h. [Mixer parameter labels](specs/project-xml/evidence.md#phase-210h-mixer-parameter-labels).** Preserve historical channel and Send label metadata without changing binding identity or numeric validation.

- **210i. [Historical Track automation](specs/project-xml/evidence.md#phase-210i-historical-track-automation).** Preserve exact points and coarse resolution between them. Compare Java 2.10.3 Audio Layer saves independently.
- **210j. [Historical mixer switches](specs/project-xml/evidence.md#phase-210j-historical-mixer-switches).** Recover the two early TypeScript forms including a disabled Master mixer. Keep non-unity volume unresolved.
- **210k. [Legacy link identity](specs/project-xml/evidence.md#phase-210k-legacy-link-identity).** Refuse accidental mixer and Clips links when converting Audio Layer IDs. Preserve safe, unlinked normalization.

- **211. Cross-application composition.** Extend Phase 178 through nested layers, patterns, automation, tempo and media. Edit and reopen in both apps, verify saved-state undo, compare CSD and measured WAV, cancel another render and check recovery. Keep playback, offline and physical results separate. See [211a Two-way authored composition exchange](changes/exchange-authored-composition/proposal.md), [211b Exchanged composition audio](changes/compare-exchanged-composition-audio/proposal.md).

#### Desktop polish

- **212. Focus and commands.** Compare populated menus, keyboard routing, native prompts, accessibility and dock/float restoration across the 26 panels. Carry forward the zoomed and constrained visual audit. See [212a Populated panel commands](changes/audit-populated-panel-commands/proposal.md), [212b Floating command ownership](specs/desktop-workbench/evidence.md#phase-212b-floating-command-ownership).
- **213. Score and application zoom.** Compare [Electron wheel handling](../packages/blue-app/src/renderer/components/workbench/panels/score/useScoreWheelZoom.ts) with GPUI on real devices. Separate Ctrl/pinch from layer height modifiers and preserve the pointer beat and follow state. Electron writes `zoomIterations`. Resolve transient versus persisted Score magnification explicitly before changing saved data. If persisted, require typed history, undo and cross-app reopen. Keep the physical app zoom checks separate. See [213 Score gesture routing and persistence decision](changes/qualify-score-wheel-gestures/proposal.md).

#### Reliability and performance

- **214. Recovery and retirement.** Exercise competing saves, draft recovery, multi-window shutdown, repeated player and worker retirement, blocked helpers and stale callbacks. Count retained resources deterministically. See [214a Competing saves and draft recovery](changes/exercise-competing-save-recovery/proposal.md), [214b Player and worker retirement counts](changes/count-retired-playback-and-workers/proposal.md).
- **214c. [Permission and dispatch failures](specs/desktop-workbench/evidence.md#phase-214c-control-lifecycle).** Inject worker failures around [MCP replies](../apps/blue-gpui/src/workbench/control_actions.rs) and [launcher recall](../apps/blue-gpui/src/engine/server/launcher.rs). A poisoned reply cannot authorize a change or a render after a picker. Resolve or retire a request once, outside the lock. Distinguish known unsent requests from uncertain sends, reconcile by run and request, and prevent duplicate fallback.
- **214d. [Clip refresh retirement](specs/desktop-workbench/evidence.md#phase-214d-clip-refresh-retirement).** Treat poisoned lock acquisition, a failed condition wait or a worker unwinding outside its lock in [Clip refresh](../apps/blue-gpui/src/engine/server/launcher/refresh.rs) as a terminal fault for that pass. Wake both sides and fence prepared, pending and retried work. Test Stop, failed bookkeeping after acknowledgement, stale revisions, Undo and a fresh Play. Retain ordinary cancellation as a separate outcome.
- **214e. Live routing and playback state.** Validate a detached gate and rack update before publishing it. In [live routing](../rust/crates/blue-data/src/project/csd/live_mixer/routing.rs), gate, desired-control, scheduled and server observation paths, distinguish poisoned state from a normal binding change. Retire the affected run, preserve the document and never unmute a channel by default. Test pending previews, removed muted strips, late acknowledgements, uncertain sends and replay. Track [model validation](specs/csd-generation/evidence.md#phase-214e1-live-mixer-projection) separately from [desktop retirement](specs/desktop-workbench/evidence.md#phase-214e2-playback-retirement). Fault injection belongs in deterministic tests, with no live device required.
- **215. Large-project performance.** Extend Phase 179 with matched opt-in desktop startup, memory, dense timeline and editor interaction, history growth, compile-to-audio, stop/replay and render cancellation measurements. Reassess migration readiness against documented workflow and platform gaps. Release selection remains a separate decision. See [215a Matched desktop composition measurements](changes/measure-desktop-composition-workloads/proposal.md), [215b Desktop audio lifecycle measurements](changes/measure-desktop-audio-lifecycle/proposal.md), [215c Migration evidence reconciliation](changes/reassess-desktop-migration-gates/proposal.md).

The [215 protocol and offline results](specs/rust-development/evidence.md#phase-215-desktop-measurement-protocol) separate prepared engine inputs from unmeasured desktop operations. [Candidate eligibility](specs/rust-development/migration-readiness.md#phase-215c-release-gates) remains open.

#### Audits after the planned phases

- **216. [OpenSpec audit](specs/rust-development/evidence.md#phase-216-openspec-audit).** Verify current requirements, active versus archived work, duplicate or obsolete changes, delivery records, inventory links, evidence quality and named verification gaps. Preserve unresolved hardware checks and the record of unrun scenarios.
- **217. [Rust engineering audit](specs/rust-development/evidence.md#phase-217-engineering-audit).** Review organization, ownership and boundaries, simple design, duplicated behavior, history and cancellation, error recovery and test strength. Rank concrete risks with source references, tests and bounded remedies. Avoid refactoring solely because a file is large.
  - Recheck [mixer mutations](../rust/crates/blue-data/src/project/mixer/editing.rs) for validate-before-write on both halves of linked renames and batch replay. An error after the first swap is too late. Verify gate count and ordering against enabled Sends and outputs, including surplus gates. Test the maintained BlueX7 module markers against the embedded asset. Reserve fallible APIs for recoverable errors.
  - Review production boundaries separately from inline tests. Compare extracting launcher admission, pass ownership and reporting against the cost of splitting lifecycle invariants. Classify dropped results by consequence, particularly dispatch and cleanup, obsolete weak views and platform-only unused arguments. Resolve or document nonstandard module paths in library conflict handling, BlueX7 diagram data, launcher tests and shared test fixtures.
  - Trial Clippy checks for undocumented unsafe blocks and debug macros in both pinned workspaces, including optional/platform paths. Keep hardware qualification distinct from runner builds and simulations. Review existing Windows coverage before adding targeted tests. Avoid blanket suppression, unwrap bans or size quotas.
- **218. [Rust cutover plan](specs/rust-development/migration-readiness.md#phase-218-cutover-and-archival-plan).** Identify default build, install, update, packaging and release entry points. Inventory dependencies on Electron, TypeScript, fixtures, database migrations, toolchains and notices. Rehearse compatibility and rollback in isolation. Propose a staged switch to Rust and criteria for archiving Electron while preserving the reference. Keep release defaults, tags and archival unchanged pending a separate decision.
- **219a. [Ordered XML upgrades](specs/project-xml/evidence.md#phase-219a-ordered-xml-upgrades).** Pin the project file version independently of generator metadata and exercise release boundaries against the live Electron reader.
- **219b. [Historical classes and widgets](specs/project-xml/evidence.md#phase-219b-historical-script-classes-and-widgets).** Recover the two Java Rhino aliases and verify reusable BSB fields and stable slider reloads.
- **219c. [Embedded CSD SoundObjects](specs/project-xml/evidence.md#phase-219c-embedded-csd-soundobjects).** Preserve Electron payloads with their timing and references and diagnose unsupported compilation.
- **219d. [Migration audit disposition](specs/project-xml/evidence.md#phase-219d-migration-audit).** The [loader inventory](specs/project-xml/loader-inventory.md) closes 210b. Keep the [affected release gates](specs/project-xml/migration-audit.md#audit-disposition) open, including #770 rollback, legacy precision and non-unity volume.

### Migration follow-through

- **220. [Review triage](specs/rust-development/review-followups.md).** Map all 21 reported open findings to an existing check, policy decision or testable follow-up. Keep measurements tied to their original revision.
- **221. [BSB exchange](specs/project-xml/evidence.md#phase-221-bsb-exchange).** Both readers preserve the #770 envelope and tiny positive fonts across saves. Older readers still need qualification. Before widening Electron disk instrument import, retain root Group metadata and child parameter bindings across UI snapshots.
- **222. [Historical mixer volume](specs/project-xml/evidence.md#phase-222-historical-mixer-volume).** Retain the old scalar independent of dB and automation. Verify current XML interchange, fader edits, deletion, undo and both CSD profiles.
- **223. [Early automation](specs/project-xml/evidence.md#phase-223-early-automation).** Recover unquantized historical mixer controls within their proven bounds. Keep the retired quantizers and ambiguous active curves guarded.
- **224. [Nested library XML](specs/project-xml/evidence.md#phase-224-nested-library-xml).** Rust reads three nested Java folder aliases. Both clients now retain mixed sibling order on exchange and preserve new same-name sibling folders during manual import. Keep older index ties and original Java writer evidence separate.
- **225. [Reference and time limits](specs/project-xml/evidence.md#phase-225-reference-and-time-limits).** Keep source keys distinct from generated IDs. Check the two mixed ordinal conventions, automation ownership, project PPQ and large coordinates on native and WebAssembly.
- **225b. [Explicit timing](specs/project-xml/evidence.md#phase-225b-explicit-timing).** Retain the unsupported timing sentinel and repeat point on Zak and embedded CSD objects. Normalize inert Comment and AudioFile markers.
- **226. [Inactive Machine timing](specs/project-xml/evidence.md#phase-226-inactive-machine-timing).** Preserve Audio Machine and Sound timing across transfer and recurring Pattern rows. Restore the exact mode on undo after enabling Score or Both.
- **227. [Named control lines](specs/project-xml/evidence.md#phase-227-named-control-lines).** Retain inactive timing on LineObject across copies, movement and multiple saves. Normalize empty line names before checking for duplicates on import. Follow up separately on direct Electron editor patches and addLine calls that can author conflicting names.
- **228. [Migration verification](specs/project-xml/evidence.md#phase-228-corpus-process-checks).** Bound native XML test exchanges and verify large input, failed reads, replacement checks and repeated scans on two Node versions.

### Desktop follow-ups

Use the [source recheck and acceptance cases](specs/rust-development/review-followups.md) to scope independent OpenSpec changes. Start with 230 recovery and example repair, 231 Windows qualification in parallel, 232 measured playback and edit responsiveness, 233 draft and shutdown behavior, 234 diagnostics, 235 Output and visual checks, then 236 ownership and maintainability. Preserve the existing [release decision](specs/rust-development/migration-readiness.md#phase-215c-release-gates).

- **230. [Project recovery](specs/desktop-workbench/evidence.md#phase-230-project-recovery).** Keep committed work in private leased snapshots and write a compatible `.blue~` when safe. Offer restoration or fresh installation for a missing Examples folder. Follow up on native prompts and preserving unapplied buffers.
- **230b. [Abandoned temporary CSD cleanup](specs/desktop-workbench/evidence.md#phase-230b-temporary-csd-review).** Review old project-folder candidates and verified, inactive Rust-owned playback snapshots after recovery. Keep files by default. Never sweep system temporary files by prefix.
- **230c. Open recovery copies.** Use the same Open, Welcome and drop paths for `.blue` and `.blue~`. Rescue a missing Recent original, distinguish inaccessible files, keep active copies protected and recover to a modified project with Save As. No implicit access to media or scripts.
- **230d. Close and Quit.** Resolve Save, Don’t Save or Cancel once per project, including detached drafts, and stop Quit on stale decisions, failed saves and conflicts. File → Close Project returns to Welcome for the last project.
- **230e. Project navigation.** Match existing owners by file identity on Open, Recents and drop. Support deliberate copies with save-conflict protection, Previous and Next Project, and opening several files with independent errors.
- **230f. Missing media on Open.** Offer explicit folder access after recovery and temporary file review, then use the existing discovery and undoable relinking flow. Respect refusal and discard stale replies.
- **230g. Project activation.** Add an optional user Python library for authorized Jython sessions with packaged precedence. Separately compare missing and orphaned Mixer channels with Java and check routing and effects through reload. Keep authored channels intact.
- **230h. Launch and file preferences.** Respect a preferred folder alongside session and project locations. Handle multiple paths, local file URIs and caller-relative launch paths. Match Java’s CSD compilation flags where supported, with explicit permissions, independent failures and safe output handling.
- **231. [Windows verification](specs/rust-development/evidence.md#phase-231-windows-verification).** Full desktop tests and authenticated real-engine loopback are wired into CI. Collect the native results and verify device behavior.
- **232. [Score progress and generated views](specs/desktop-workbench/evidence.md#phase-232-score-progress-and-generated-views).** Measure remaining synchronous command costs and visible tapePiece editor work separately.
- **233. [Independent drafts and retirement](specs/desktop-workbench/evidence.md#phase-233-independent-drafts-and-retirement).** Closing a Track applies only its instrument text. Check competing drafts before a prompt and stop the old session once.
- **234. [Engine and preference failures](specs/desktop-workbench/evidence.md#phase-234-engine-and-preference-failures).** Identify the failed pass and report preference writes that need attention.
- **235. [Output and Score controls](specs/desktop-workbench/evidence.md#phase-235-output-and-score-controls).** Keep earlier diagnostics readable, follow new output at the bottom and reveal focused toolbar commands.
- **236. [Desktop ownership](specs/rust-development/evidence.md#phase-236-desktop-ownership).** Keep Markers registration together, decode Score section types once and use measured build costs to guide future extractions.
- **Live editing follow-up after 233.** Keep unsaved project state independent from each instrument's last acknowledged audio version. During playback show Modified, Applying, Failed or Next Play on the affected editor. Send only an explicit Apply to Audio for source changes. Validate a candidate before replacement, keep the previous sound on failure, and let only the matching pass and revision acknowledge success. Exercise edits during compilation, undo to the sounding version, reopened windows, stop and replay. Preserve immediate performance controls. Evaluate selection-based code execution separately under existing permissions.

### Parallel platform work

Continue this work alongside the numbered phases. Record results and outstanding checks in the [platform inventory](specs/rust-development/platforms.md). Keep these as independent changes so editor work can proceed while native runners or devices are unavailable.

1. Check the [configured Linux and Windows jobs](../.github/workflows/desktop-checks.yml) early. Fix build failures and verify the selected tests actually run on each system.
2. Prioritize Windows managed engine loopback TCP using the [engine references](#engine-references). Qualify startup, loss, stop/replay, child teardown, controls, meters and scheduling.
3. Connect loss-aware Linux and Windows MIDI input in GPUI. Optional host discovery alone does not enable input. Check disconnect, rapid replug, held-note release and explicit reconnect. Compare the current macOS backend with `midir` on real hardware before retiring handwritten CoreMIDI.
4. Qualify Linux and Windows packaging separately. Track libzmq qualification, Windows file identity, native BSB fonts and geometry, and window management independently.
5. Record physical audio and MIDI, [zoom latency](changes/add-app-zoom/tasks.md) and multi-display checks per device and platform as hardware becomes available.

### Post-parity — Native Unified Library storage and migrations

**Completed (Milestones A and B).** Electron and GPUI share the same writable `blue_libraries.sqlite` and profile format without any desktop Node.js helper or `packages/blue-app` runtime coupling. This milestone is independent of the broader Node.js and pnpm developer-tooling decision.

1. **Milestone A — Native Unified Library storage** (`2026-12-21-native-unified-libraries`, [evidence](specs/rust-development/evidence.md#native-unified-library-storage-backend)). Implemented the native `rusqlite` repository inside `blue-host` (`unified-library` feature), matching v1/v2 schema and Machine metadata migration, `.startup.sqlite`/`.lease.sqlite` cross-process locks, `blue-libraries-state.json`, backup/fresh recovery with rollback, FNV-1a payload hashing, verbatim raw XML preservation, NFKC search normalization, and legacy Java XML import/export. Rust owns the canonical implementation. The Electron betas remain compatibility peers for existing profiles. Run [the two-client comparison](../rust/parity/library-interop.mjs) through `pnpm rust:libraries:test` on disposable profiles when changing storage or migrations.
2. **Milestone B — Native Blue Share and Node helper removal** (`2026-12-21-native-blue-share`, [evidence](specs/rust-development/evidence.md#native-blue-share-and-removal-of-node-library-helper)). Implemented Blue Share natively with `ureq` and `rustls` (strict host-only cookies, redirect refusal, 16 MiB cap, allowlisted error projection, XML publish validation, `410` removal, `401` expiry, and reconciliation fencing), flattened `Client::open` / `Client::recover` and `rust/crates/blue-host/src/libraries/` (zero `native`/`Backend`/`Runtime` indirection), removed `rust/libraries/` and `apps/blue-gpui/library-bundle.sh`, and tightened `scripts/check-desktop-dependencies.mjs` to enforce zero desktop Node helper exceptions.
3. **Remaining open items.** Production Blue Share authorization, remembered session persistence, and the separate post-parity decision on broader Node.js/pnpm developer tooling remain open. Electron keeps its own client.

## Carry forward

- Measure large-project open and save before changing I/O and keep conflict checks at publication. Reconsider Electron archival after feature parity.

- Preserve [Phase 81.5 Score authoring](specs/project-editing/evidence.md#phase-815-score-authoring) behavior. An absent arrangement loads empty. After checking for a historical root PolyObject to migrate, the loader seeds a group and layer if the Score is still absent. An explicitly empty Score stays empty. Keep the [native regression](../rust/crates/blue-data/tests/score_layout.rs) and [parity cases](../rust/parity/structure20.mjs) in sync.
- App zoom is implemented. Controlled visible latency, physical keyboard and display checks remain open under `add-app-zoom`. Check active changes before scheduling. See [desktop verification](specs/desktop-workbench/evidence.md).
- Keep [XML round trips](specs/project-xml/evidence.md#bundled-project-inventory), [CSD generation](specs/csd-generation/evidence.md#bundled-project-generation), editing support and real playback separate. A passing import cannot prove the other three.
- Keep external execution and audio explicit. Revisit broader project permissions after the workbench reaches Electron parity. Reassess WASM replay limits with a real consumer. Replacing Electron release jobs requires a separate decision and [distribution review](../LICENSING.md#rust-dependency-and-bundle-review).
- **After Electron feature parity**, revisit removing Node.js and pnpm from desktop development and releases. Evaluate Cargo aliases and a small `xtask` for orchestration, license checks and packaging. Keep CMake and Maven for the engine and Java helper. Try a pinned standalone OpenSpec CLI with Blue’s delivery checks. Verify a clean desktop build, test run and package with Node and pnpm absent. Decide which JavaScript tooling to retain separately for WASM consumers, browser tests, reference comparisons and documentation.
- **After Electron feature parity**, update the [changelog](../CHANGELOG.md) by [its guide](../docs/changelog.md) and update the READMEs, starting with the [root](../README.md), [desktop](../apps/blue-gpui/README.md), [Rust](../rust/README.md) and [engine](../native/blue-engine/README.md) ones. Cover what users of the Electron application will notice, new permissions and settings, and intentional differences. Remove statements about unfinished work that no longer hold.
