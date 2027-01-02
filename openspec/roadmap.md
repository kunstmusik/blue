# Rust development roadmap

Use [current capabilities](specs/) for behavior, [active changes](changes/) for scope and [delivery](delivery.md) for the workflow. Review this page when a capability lands or priorities change. Keep detailed plans in their changes and verification in capability evidence. The sequence below is provisional and never authorizes edits or commits by itself.

**Current direction.** [Blue for Rust/GPUI](../apps/blue/README.md) is the main desktop app. The Electron beta is retired as the development target. Keep it available for compatibility checks and earlier beta maintenance. See the [Rust beta release sequence](#phase-410--integrate-the-rust-desktop), the [earlier assessment](specs/rust-development/migration-readiness.md#phase-395-candidate-assessment) and [remaining work](#remaining-automation).

**Migration goal.** A composer can open an existing Electron composition in Rust, continue editing, save, reopen in either application and produce equivalent audio without losing authored data. Stable promotion and Electron archival require separate decisions.

See [Phases 161–165](#next-acceptance-checks), [parity tracking and CI](#parity-tracking-and-ci-by-phase-165), [provisional Phases 166–180](#provisional-phases-166180) and [parallel platform work](#parallel-platform-work).

## Starting point

Through Phase 65.5, the workbench has separate project sessions, stable placement identities, reversible operations, markers and snap, and GenericScore creation, duplication, removal, movement and resizing. [PatternObject grids](specs/project-editing/evidence.md#phase-24-patternobject-grids) support step painting, row mute, [row text](specs/project-editing/evidence.md#phase-25-pattern-row-text) and [row and grid edits](specs/project-editing/evidence.md#phase-26-pattern-rows-and-dimensions). [Object properties](specs/project-editing/evidence.md#phase-23-score-object-properties) support placed GenericScores, PolyObjects, PatternObjects and PianoRolls, including nested timelines. The piano roll supports [selecting and moving](specs/project-editing/evidence.md#phase-27-piano-roll-note-movement) a note and [resizing either edge](specs/desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing). It also supports [drawing and removing notes](specs/project-editing/evidence.md#phase-29-piano-roll-note-creation-and-removal) with stable runtime keys. [Chord editing](specs/project-editing/evidence.md#phase-30-piano-roll-group-edits) adds rectangle selection, Shift-click, Select All and single-step group moves, trims and removals. The [note clipboard](specs/project-editing/evidence.md#phase-31-piano-roll-clipboard) supports copy, cut and paste across placements in the same project window. The [PianoRoll Properties tab](specs/desktop-workbench/evidence.md#phase-32-piano-roll-properties) edits the instrument, note template, base frequency, pitch method and transposition. [Scale import and reset](specs/project-editing/evidence.md#phase-33-piano-roll-scales) preserve authored note coordinates and keys. [Additional Fields](specs/project-editing/evidence.md#phase-34-piano-roll-field-definitions) supports editing definitions without losing existing values. [Note values and overrides](specs/project-editing/evidence.md#phase-35-piano-roll-note-values) support per-note templates and group field changes. [Snap and ruler controls](specs/desktop-workbench/evidence.md#phase-36-piano-roll-timing) support a per-roll grid and local or inherited ruler rows. [Text editing](specs/project-editing/evidence.md#piano-roll-text-preservation) preserves template separators and legacy field names. [Group edits](specs/project-editing/evidence.md#phase-22-group-edits) support multiple selection, cross-layer moves and a per-window score clipboard. [Layer headers](specs/project-editing/evidence.md#phase-21-layer-controls) support names, colors, mute, solo and row height. See [project editing](specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) and [desktop evidence](specs/desktop-workbench/evidence.md). At Phase 65.5 Electron was the shipped app and the visual and behavioral reference.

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

| Phase | OpenSpec change                                                                         | Acceptance example                                                                             |
| ----- | --------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| 57    | [Phase 57](specs/desktop-workbench/evidence.md#phase-57-channel-strip-groups-and-gates) | Mute a linked Audio strip, solo a wet Subchannel, save, undo and restore both views.           |
| 58    | [Phase 58](specs/desktop-workbench/evidence.md#phase-58-mixer-faders)                   | Drag and enter gain precisely, cancel a gesture and measure the saved gain in a WAV.           |
| 59    | [Phase 59](specs/desktop-workbench/evidence.md#phase-59-mixer-panning)                  | Compare mono, Balance, Stereo Pan and Dual Pan using separate output signals.                  |
| 60    | [Phase 60](specs/desktop-workbench/evidence.md#phase-60-project-effects)                | Create a project effect and edit two independent copies on different strips.                   |
| 61    | [Phase 61](specs/desktop-workbench/evidence.md#phase-61-mixer-routing)                  | Rename and remove a Subchannel with multiple incoming paths, reject feedback and undo exactly. |
| 62    | [Phase 62](specs/desktop-workbench/evidence.md#phase-62-mixer-sends)                    | Hear the difference between Pre and Post, and reject a paste to a replaced Subchannel.         |
| 63    | [Phase 63](specs/csd-generation/evidence.md#phase-63-mixer-meter-generation)            | Compare opt-in taps and typed bindings with TypeScript. Keep disk CSD unchanged.               |
| 64    | [Phase 64](specs/desktop-workbench/evidence.md#phase-64-engine-meter-readback)          | Read real levels from the playing engine and discard late frames across stop and replay.       |
| 65    | [Phase 65](specs/desktop-workbench/evidence.md#phase-65-mixer-meters)                   | Verify meter profiles, clipping, reset and signal attribution in docked and floating views.    |

Phase 57 supplies stable targets for the remaining strip and routing edits. Phase 58 supplies the gesture rules for pan and sends. Phase 62 uses the clipboard from Phase 60 and the validator from Phase 61. Metering uses the compiler bindings from Phase 63, the measured engine frames from Phase 64 and the [project preferences](specs/project-editing/evidence.md#phase-65-mixer-meter-preferences) from Phase 65.

### Engineering baseline before automation

Phase 65.5 is complete. Use the [standalone source check](../rust/README.md#standalone-builds), [desktop checks](../apps/blue/README.md#checks) and full live comparisons. The [effects experiment](specs/rust-development/evidence.md#effect-storage-experiment) retained boxed effects and reuses the detached candidate for batched value and definition edits. Keep compact inverses and explicit dependencies for new editors. The [archive prerequisites](specs/rust-development/evidence.md#integrated-checks-and-archive-prerequisites) include ten Electron-only originals. Keep both source trees and today's release defaults.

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
- [Phase 106](specs/desktop-workbench/evidence.md#phase-106-multiple-live-mixer-destinations) extends live routing beyond a single Subchannel and tests mixed graphs, channel state, feedback rejection and stale revisions.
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

**Original evaluation plan.** The [application MIDI decision](changes/simplify-midi-input/design.md) supersedes the original comparison gate, reader choice, panel lifetime and discovery policy below. The owner approved midir after testing the Apple silicon trial. Retain the outstanding physical checks. Keep [Phase 103.5](specs/desktop-workbench/evidence.md#phase-1035-managed-midi-input) as the baseline. Match Electron’s [MIDI Input panel](../packages/blue-app/src/renderer/components/workbench/panels/MidiInputPanel.tsx) and [permissions](../packages/blue-app/src/main/midi-permission.ts). Deliver the following in independently reviewed changes.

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
- **[Phase 155](specs/desktop-workbench/evidence.md#phase-155-local-control-and-score-inspection).** A. Compare OSC behavior. B. Verify MCP coverage and lifecycle. The summary is read-only. Editing, transport and rendering now have scoped user permissions. Additional operations require separate review.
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
- **[Phase 180. Migration decision review.](specs/rust-development/migration-readiness.md)** Electron remains the release default. Keep the composition round trip, physical and platform release blockers, rollback and candidate qualification visible. Release selection and Electron archival require separate decisions. Any expansion beyond existing explicit External command grants or approved MCP operations, and production Blue Share authorization, require separate approval.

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

Phases 192–193 address hosted desktop failures and [downloadable test installers](../apps/blue/packaging/README.md). Keep tagged release selection, signing and real-device qualification separate. Record actual runner results in [platforms](specs/rust-development/platforms.md).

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

- **211. Cross-application composition.** Extend Phase 178 through nested layers, patterns, automation, tempo and media. Edit and reopen in both apps, verify saved-state undo, compare CSD and measured WAV, cancel another render and check recovery. Keep playback, offline and physical results separate. See [211a Two-way authored composition exchange](specs/desktop-workbench/evidence.md#phase-332-exchange-the-welcome-composition), [211b Exchanged composition audio](changes/compare-exchanged-composition-audio/proposal.md).

#### Desktop polish

- **212. Focus and commands.** Compare populated menus, keyboard routing, native prompts, accessibility and dock/float restoration across the 26 panels. Carry forward the zoomed and constrained visual audit. See [212a Populated panel commands](changes/audit-populated-panel-commands/proposal.md), [212b Floating command ownership](specs/desktop-workbench/evidence.md#phase-212b-floating-command-ownership).
- **213. Score and application zoom.** Compare [Electron wheel handling](../packages/blue-app/src/renderer/components/workbench/panels/score/useScoreWheelZoom.ts) with GPUI on real devices. Separate Ctrl/pinch from layer height modifiers and preserve the pointer beat and follow state. Electron writes `zoomIterations`. Resolve transient versus persisted Score magnification explicitly before changing saved data. If persisted, require typed history, undo and cross-app reopen. Keep the physical app zoom checks separate. See [213 Score gesture routing and persistence decision](changes/qualify-score-wheel-gestures/proposal.md).

#### Reliability and performance

- **214. Recovery and retirement.** Exercise competing saves, draft recovery, multi-window shutdown, repeated player and worker retirement, blocked helpers and stale callbacks. Count retained resources deterministically. See [214a Competing saves and draft recovery](specs/desktop-workbench/evidence.md#phase-344-competing-save-comparison), [214b Player and worker retirement counts](specs/desktop-workbench/evidence.md#phase-337-drain-stalled-library-work).
- **214c. [Permission and dispatch failures](specs/desktop-workbench/evidence.md#phase-214c-control-lifecycle).** Inject worker failures around [MCP replies](../apps/blue/src/workbench/control_actions.rs) and [launcher recall](../apps/blue/src/engine/server/launcher.rs). A poisoned reply cannot authorize a change or a render after a picker. Resolve or retire a request once, outside the lock. Distinguish known unsent requests from uncertain sends, reconcile by run and request, and prevent duplicate fallback.
- **214d. [Clip refresh retirement](specs/desktop-workbench/evidence.md#phase-214d-clip-refresh-retirement).** Treat poisoned lock acquisition, a failed condition wait or a worker unwinding outside its lock in [Clip refresh](../apps/blue/src/engine/server/launcher/refresh.rs) as a terminal fault for that pass. Wake both sides and fence prepared, pending and retried work. Test Stop, failed bookkeeping after acknowledgement, stale revisions, Undo and a fresh Play. Retain ordinary cancellation as a separate outcome.
- **214e. Live routing and playback state.** Validate a detached gate and rack update before publishing it. In [live routing](../rust/crates/blue-data/src/project/csd/live_mixer/routing.rs), gate, desired-control, scheduled and server observation paths, distinguish poisoned state from a normal binding change. Retire the affected run, preserve the document and never unmute a channel by default. Test pending previews, removed muted strips, late acknowledgements, uncertain sends and replay. Track [model validation](specs/csd-generation/evidence.md#phase-214e1-live-mixer-projection) separately from [desktop retirement](specs/desktop-workbench/evidence.md#phase-214e2-playback-retirement). Fault injection belongs in deterministic tests, with no live device required.
- **215. Large-project performance.** Extend Phase 179 with matched opt-in desktop startup, memory, dense timeline and editor interaction, history growth, compile-to-audio, stop/replay and render cancellation measurements. Reassess migration readiness against documented workflow and platform gaps. Release selection remains a separate decision. See [215a Matched desktop composition measurements](changes/measure-desktop-composition-workloads/proposal.md), [215b Desktop audio lifecycle measurements](changes/measure-desktop-audio-lifecycle/proposal.md), [215c Migration evidence reconciliation](specs/rust-development/migration-readiness.md#phase-339-candidate-assessment).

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
- **230c. [Open recovery copies](specs/desktop-workbench/evidence.md#phase-230c-open-recovery-copies).** File, Welcome and drop accept `.blue~`. Recent Projects can find a surviving backup when the original disappeared. Keep Save As and explicit grants separate.
- **230d. [Close and Quit](specs/desktop-workbench/evidence.md#phase-230d-close-and-quit).** Resolve each project once. The last Close Project returns to Welcome. Explicit Quit stops when a decision is cancelled or a save fails.
- **230e. [Project navigation](specs/desktop-workbench/evidence.md#phase-230e-project-navigation).** Open multiple projects. Phase 244 supersedes the duplicate and destination choices. Cycle between projects without stopping on their detached panels.
- **230f. [Missing media on Open](specs/desktop-workbench/evidence.md#phase-230f-missing-media-on-open).** Offer a folder after recovery and temporary file review. Allow cancellation, manual retry and undoable relinking without granting script access.
- **230g. [Project activation](specs/desktop-workbench/evidence.md#phase-230g-project-activation).** Capture a trusted Python library for authorized sessions and preserve unmatched Mixer channels. See [the Mixer compatibility audit](specs/project-xml/evidence.md#phase-230g-arrangement-and-mixer-preservation).
- **230h. [Launch and file preferences](specs/desktop-workbench/evidence.md#phase-230h-launch-and-file-preferences).** Accept local file URIs and multiple paths. Compile a project to a new disk CSD. Check package startup separately from help text. Keep the [preferred folder](specs/desktop-workbench/evidence.md#phase-230h-preferred-project-folder) separate from grants.
- **230i. [Project Messages](specs/desktop-workbench/evidence.md#phase-230i-project-messages).** Keep successful load warnings separate from engine output. Show the warning count without changing focus. Keep the count in Output at constrained heights.
- **230j. [Library drafts](specs/desktop-workbench/evidence.md#phase-230j-library-drafts).** Offer Save All, Discard and Cancel separately from a project save. Count parked drafts, stop on conflicts or uncertain writes and keep unresolved editors available.
- **230k. [Audio startup recovery](specs/desktop-workbench/evidence.md#phase-230k-audio-startup-recovery).** Guard [service startup and termination](specs/desktop-workbench/evidence.md#phase-230k-desktop-lifetime) and [one-shot ownership](specs/host-execution/evidence.md#phase-230k-one-shot-ownership). Retry a confirmed startup timeout once before engine admission. Keep manual recovery specific to the original Play request. Full physical and abrupt-exit workflow qualification remains open.
- **230l. [Local media resolution](specs/host-execution/evidence.md#phase-230l-local-media-resolution).** Resolve local file URIs, project-relative files and bare filenames in the authorized folder, including project media and SFDIR fallback. Use the same checks for discovery, preview, repair and render.
- **230m. [Installed workflows](specs/rust-development/evidence.md#phase-230m-installed-workflows).** Run the delivered app against disposable profiles. Verify resources, save a copy, reopen it and demonstrate rejection of a mismatched engine report without losing the project. Qualify release jobs separately.
- **230n. [MIDI startup](specs/desktop-workbench/evidence.md#phase-230n-midi-startup).** Startup connections require a separate opt-in per input. A single scan is available to the first eligible project per launch. Manual reconnection remains required after loss. Hardware and nonmacOS input checks remain open.
- **231. [Windows verification](specs/rust-development/evidence.md#phase-231-windows-verification).** Full desktop tests and authenticated real-engine loopback are wired into CI. Collect the native results and verify device behavior.
- **232. [Score progress and generated views](specs/desktop-workbench/evidence.md#phase-232-score-progress-and-generated-views).** Measure remaining synchronous command costs and visible tapePiece editor work separately.
- **233. [Independent drafts and retirement](specs/desktop-workbench/evidence.md#phase-233-independent-drafts-and-retirement).** Closing a Track applies only its instrument text. Check competing drafts before a prompt and stop the old session once.
- **234. [Engine and preference failures](specs/desktop-workbench/evidence.md#phase-234-engine-and-preference-failures).** Identify the failed pass and report preference writes that need attention.
- **235. [Output and Score controls](specs/desktop-workbench/evidence.md#phase-235-output-and-score-controls).** Keep earlier diagnostics readable, follow new output at the bottom and reveal focused toolbar commands.
- **236. [Desktop ownership](specs/rust-development/evidence.md#phase-236-desktop-ownership).** Keep Markers registration together, decode Score section types once and use measured build costs to guide future extractions.
- **237. [Score audition and Follow Playback](specs/desktop-workbench/evidence.md#phase-237-score-audition-and-follow-playback).** The owning Score can interrupt a standalone selection and continue the same gesture. Follow distinguishes key repeat and focused input. Native menu interaction remains to be checked.
  - **A3.** Match [Electron’s Score canvas](../packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx). A press on an object or empty canvas stops the current standalone audition before the same press selects, starts a marquee, moves or resizes. Exclude popups, layer resize handles and the ruler. Leave preparing and shared auditions, normal playback and other projects alone. Verify stale stop requests cannot stop a newer run.
  - **A4.** Verify the [existing Follow Playback shortcut](../apps/blue/src/workbench/transport_test.rs) against [Electron’s keyboard handling](../packages/blue-app/src/renderer/hooks/use-keyboard-shortcuts.ts). Cmd+Shift+F on macOS and Ctrl+Shift+F elsewhere should toggle once per press in the owning project, including from detached Score windows. Check key repeat, focused text editors, bare F, menu and toolbar state, the independent follow-on-start preference and unchanged project history.
- **238. [Current behavior and OpenSpec](specs/desktop-workbench/evidence.md#phase-238-desktop-behavior-contracts).** Reconciled OSC network scope, MCP permissions, UDO overloads, audition gates, Follow, titles and Freeze. Optional Csound warning dialogs and global message colors remain deferred to settings work.
- **239. [BSB identity migration](specs/project-xml/evidence.md#phase-239-bsb-widget-identity).** Shared project and resource readers repair later unambiguous duplicates deterministically. R-BSB-IDENTITY warnings appear in Project Messages. Contradictory aliases still fail.
- **240. [Bounded undo](specs/project-editing/evidence.md#phase-240-bounded-undo).** Keep up to 200 complete actions and 64 MiB of estimated retained history across undo and redo. Single oversized edits require explicit confirmation and a matching repeat. Protect the last repair after a rejected save or recovery.
- **241. [SMPTE editing](specs/desktop-workbench/evidence.md#phase-241-smpte-editing).** Choose the project rulers and any of ten rate and counting combinations. Set each playhead display locally. [Editing evidence](specs/project-editing/evidence.md#phase-241-smpte-display-changes) covers precise marker entry and unchanged authored timing.
- **242. [Desktop accessibility](specs/desktop-workbench/evidence.md#phase-242-desktop-accessibility).** Check composited text, essential controls and focus colors on GPUI’s actual theme. Preserve authored project colors. Physical accessibility and full keyboard checks remain open.
- **243. [Automation fixtures](specs/csd-generation/evidence.md#phase-243-automation-fixtures).** Exercise the Java automation corpus directly in native Rust and representative projects in native and WASM parity tests. [Physical Mixer acceptance](specs/rust-development/platforms.md#physical-mixer-acceptance) remains open.
- **244. [One project Open command](specs/desktop-workbench/evidence.md#phase-244-one-project-open-command).** File → Open…, Recents and drops check the current owner, offer to switch or ask where to open a new project. Welcome opens it directly.
- **244b. [Linux prompt choices](specs/desktop-workbench/evidence.md#phase-244b-linux-prompt-choices).** Isolate Cancel, Don’t Save and Save from the underlying editor and conflicting warnings. Retest on X11 and Wayland.
- **245. [Rotated minimized tabs](specs/desktop-workbench/evidence.md#phase-245-rotated-minimized-tabs).** Side tabs run along the edge and scroll independently. Bottom tabs stay horizontal.
- **246. [Temporary panel previews](specs/desktop-workbench/evidence.md#phase-246-temporary-panel-previews).** Selecting a collapsed or minimized tab shows that panel alone. Leaving the preview dismisses it. Pin and group restore are explicit.
- **247. [Rendered desktop typography](specs/desktop-workbench/evidence.md#phase-247-rendered-desktop-typography).** Added inner label checks and aligned Score timing rows, tabs and ordinary in-window commands. Preserve named Kit check states while tracking residual label sizes.
- **248. [Controls and popup menus](specs/desktop-workbench/evidence.md#phase-248-editor-controls-and-popup-menus).** Shared inner label roles across editor buttons and selectors. Bound short menus at high zoom and preserve action state and keyboard access.
- **249. [Dialog and transient text](specs/desktop-workbench/evidence.md#phase-249-dialog-and-transient-text).** Body content, action and hint roles with read-only CSD checks. [Remaining work](changes/unify-dialog-and-transient-typography/tasks.md) includes Kit headings, accessible names and completions.
- **250. [Rendered typography audit](specs/desktop-workbench/evidence.md#phase-250-rendered-typography-audit).** The [reproducible matrix](../apps/blue/audit/README.md) covers 296 controlled views with diagnostic paint data. Keep Kit metrics and physical input, platform and display follow-ups explicit.

### Compose, perform and exchange projects

Use the [cumulative desktop workflow](electron-parity.md#cumulative-desktop-acceptance) throughout 251–260. Extend the same composition on disposable copies as each capability lands. Rust owns the design. Compare Electron controls and workflows in matching states, explain deliberate differences and update the [inventory](electron-parity.md) and capability evidence after each slice. Separate observed interaction, simulated input, direct commands, picker substitutions, measured PCM and listening. Split each named slice into its own reviewed OpenSpec change where independently testable.

- **251. [Perform the reopened composition](specs/desktop-workbench/evidence.md#phase-251b-perform-the-reopened-composition).** [251a](specs/desktop-workbench/evidence.md#phase-251a-compose-from-welcome) composes from Welcome with the Score controls through undo, redo, Save and reopen. 251b verifies Play, Stop, metered replay, WAV measurements, cancellation and retry in that session. Keep the [exchange](specs/desktop-workbench/evidence.md#phase-332-exchange-the-welcome-composition) and [audio](changes/compare-exchanged-composition-audio/tasks.md) checks open for the equivalent Electron workflow.
- **252. [Mixed-meter durations](specs/project-editing/evidence.md#phase-252h-mixed-meter-durations).** [252a](specs/desktop-workbench/evidence.md#phase-252a-score-snap-guides) draws the active grid and [252b](specs/project-xml/evidence.md#phase-252b-musical-tempo-positions) retains musical tempo anchors. [252c](specs/project-editing/evidence.md#phase-252c-track-arrangement) supports interleaved Track transforms. [252d](specs/desktop-workbench/evidence.md#phase-252d-replace-track-audio) replaces copied Track audio in place. [252e](specs/desktop-workbench/evidence.md#phase-252e-authorized-objective-duration) measures authorized groups on demand. [252f](specs/desktop-workbench/evidence.md#phase-252f-standalone-score-export) checks timing before standalone XML export. [252g](specs/desktop-workbench/evidence.md#phase-252g-extended-score-snapping) checks drag and insertion grids. [252h](specs/project-editing/evidence.md#phase-252h-mixed-meter-durations) checks mixed-meter encoding on arranged placements. Keep elapsed-time tempo anchors, authoring units, alignment across tempo changes and compiler support for qualified audio with Global Score tempo separate.
- **253. [Shared SoundObject editors](specs/desktop-workbench/evidence.md#phase-253e-user-library-piano-rolls).** [253a](specs/project-editing/evidence.md#phase-253a-direct-pattern-row-piano-rolls) and [253b](specs/desktop-workbench/evidence.md#phase-253b-clips-bin-piano-rolls) share the Piano Roll across direct Pattern sources and Clips bins. [253c Blue Live cells](specs/desktop-workbench/evidence.md#phase-253c-blue-live-cell-piano-rolls) retain their own selection, triggers and focus. [253d Project SoundObjects](specs/desktop-workbench/evidence.md#phase-253d-linked-project-piano-rolls) distinguish linked edits from independent copies. [253e User library entries](specs/desktop-workbench/evidence.md#phase-253e-user-library-piano-rolls) preserve library revisions and persistence. Compare [Electron’s editor panel](../packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectEditorPanel.tsx). Check stale targets, navigation, cancellation and the correct undo owner at each boundary.
- **254. [Libraries and BlueSynthBuilder](specs/desktop-workbench/evidence.md#phase-254g-library-bluex7-voices).** [254a Private BSB opcodes](specs/desktop-workbench/evidence.md#phase-254a-private-library-opcodes) support code and comments on existing declarations. [254b Nested control geometry](specs/desktop-workbench/evidence.md#phase-254b-nested-control-geometry) rechecks nested sizing, font fallback, menu choices, scrolling and hit testing in instruments and effects. [254c Library knobs](specs/desktop-workbench/evidence.md#phase-254c-library-instrument-knobs) support editing manually bound instrument knobs, local history, guarded saves and independent transfers. [254d1 Effect opcodes](specs/desktop-workbench/evidence.md#phase-254d1-library-effect-opcodes) covers private bodies and comments. [254d2 Effect knobs](specs/desktop-workbench/evidence.md#phase-254d2-library-effect-knobs) covers manual values and a measured gain transfer. [254e Library transfers](specs/desktop-workbench/evidence.md#phase-254e-library-drag-and-copy) guards delayed reads, shared-store changes and keyboard ownership. [254f Library score Test](specs/desktop-workbench/evidence.md#phase-254f-library-score-test) generates pending GenericScore text separately from the saved XML preview. Audition and additional object families remain open. [254g BlueX7 library voices](specs/desktop-workbench/evidence.md#phase-254g-library-bluex7-voices) supports Algorithm, Key Transpose and Feedback. Operator, envelope, SysEx and further designer workflows remain open in Libraries. Preserve presets, automation and independent transfers through the shared SQLite database. Track signature changes, additional control families, designer operations and other editors separately.
- **255. [Machine draft audio state](specs/desktop-workbench/evidence.md#phase-255c-machine-draft-audio-state).** [255a Orchestra](specs/desktop-workbench/evidence.md#phase-255a-orchestra-apply-to-audio), [255b Track](specs/desktop-workbench/evidence.md#phase-255b-detached-track-audio-state) and 255c Machine editors distinguish draft text, pending publication and confirmed instrument code. Keep live controls immediate. Wider writable graphs continue in 256. Selected code evaluation remains subject to existing permissions.
- **256. [Live meter recovery](specs/desktop-workbench/evidence.md#phase-256e-live-meter-recovery).** [256a writable BlueSynthBuilder](specs/desktop-workbench/evidence.md#phase-256a-writable-bluesynthbuilder), [256b1 bound Master Post](specs/host-execution/evidence.md#phase-256b-bound-master-post-gain), [256b2 fixed Master Pre](specs/host-execution/evidence.md#phase-256b2-fixed-master-pre-gain) and [256c paired source Pre Sends](specs/host-execution/evidence.md#phase-256c-paired-source-pre-sends) qualify separate profiles. [256d ordinary Score pan](specs/host-execution/evidence.md#phase-256d-ordinary-score-pan-settings) and 256e meter recovery include simulated refusals or interruptions and paced stereo measurements. Additional instrument types, processors, live topology, routed pan, other writers and hardware qualification remain open.
- **257. [Stretch at tempo boundaries](specs/host-execution/evidence.md#phase-257e-stretch-at-tempo-boundaries).** [The waveform cursor](specs/desktop-workbench/evidence.md#phase-257a-track-waveform-source-cursor), [Frozen previews](specs/desktop-workbench/evidence.md#phase-257b-frozen-score-waveforms), [batch progress](specs/desktop-workbench/evidence.md#phase-257c-freeze-batch-progress) and [Tracker Freeze](specs/desktop-workbench/evidence.md#phase-257d-tracker-freeze) are in place. Measured Sync and Re-Pitch within a fixed interval of a changing tempo map. Stretch across a tempo change and further Freeze contexts remain open.
- **258. [Machine Score handoff](specs/csd-generation/evidence.md#phase-258f-machine-score-handoff).** [Looping](specs/host-execution/evidence.md#phase-258a-loop-original-audio-clips), [multiple Tracks](specs/host-execution/evidence.md#phase-258b-launch-multiple-audio-tracks), [mixed scenes](specs/host-execution/evidence.md#phase-258c-launch-mixed-clip-scenes), [private Machine voices](specs/csd-generation/evidence.md#phase-258d-private-machine-clip-voices) and [pending control guards](specs/host-execution/evidence.md#phase-258g-pending-clip-controls), plus [mixed refresh](specs/host-execution/evidence.md#phase-258e-mixed-loop-refresh), have separate capture checks. A private Machine can return to eligible root Track Score notes. Recorded Score handoff, broader editor coverage and other playback profiles remain follow-ups.
- **259. [Pattern field focus](specs/desktop-workbench/evidence.md#phase-259f-pattern-field-focus).** [Pattern rows](specs/desktop-workbench/evidence.md#phase-259a-live-pattern-rows), [Machine triggers](specs/project-editing/evidence.md#phase-259b-literal-machine-triggers), [recording repair](specs/desktop-workbench/evidence.md#phase-259c-live-recording-repair) and [audition handoffs](specs/desktop-workbench/evidence.md#phase-259d-pending-audition-handoffs) cover separate parts of Live performance. Private audio triggers and Repeat, nested Machines and additional inline editors remain open.
- **260. [Desktop example audio](specs/desktop-workbench/evidence.md#phase-260b-desktop-example-audio).** [Portable bidirectional edits](specs/csd-generation/evidence.md#phase-260a-exchange-reviewed-examples), [offline audio after exchange](specs/csd-generation/evidence.md#phase-260g-offline-audio-after-exchange) and [desktop observations](specs/rust-development/bundled-project-compatibility.md) cover two reviewed package paths. Remaining desktop paths are unrun. Preserve explicit per-case grants, review and digest checks. Keep the two exchange studies and platform qualification distinct from this controlled playback. [Qualification and rollback](specs/rust-development/migration-readiness.md#phase-260c-decision-gates) still require separate decisions.
  - **Follow-up checks.** [Machine compilation retirement](specs/desktop-workbench/evidence.md#phase-260d-machine-compilation-retirement), [Freeze script preflight](specs/desktop-workbench/evidence.md#phase-260e-freeze-script-preflight), [Bounded library previews](specs/desktop-workbench/evidence.md#phase-260f-bounded-library-previews).

Alongside these phases, continue Linux and Windows playback, MIDI, packaging, file dialog and window checks in the [platform inventory](specs/rust-development/platforms.md). Separate builds, simulation and physical evidence. Complete outstanding visual comparisons in their active changes as surfaces are touched. Keep timing opt-in for [dense timelines and large BSB interfaces](changes/measure-desktop-composition-workloads/tasks.md), [repeated playback](changes/measure-desktop-audio-lifecycle/tasks.md), [retained memory and worker shutdown](specs/desktop-workbench/evidence.md#phase-337-drain-stalled-library-work).

### Dynamic Mixer gesture parity

The goal is a **fully dynamic Mixer during playback**. Use the [gesture matrix](specs/desktop-workbench/live-mixer-gestures.md) and [Electron inventory](electron-parity.md) to track each action through the UI, project history, engine confirmation and measured sound. An editable chain or uninterrupted transport alone cannot establish this. Rust owns the implementation. [Live effects](../specs/130-live-mixer-effects/spec.md), [Orchestra changes](../specs/131-dynamic-orchestra-crud/spec.md), [dynamic routing](../specs/132-dynamic-mixer-routing/spec.md) and [shared Project Audio](../specs/133-share-bluelive-audio/spec.md) define the reference workflows.

- **261. Reorder a ringing effect.** [Verified on a stereo Score](specs/desktop-workbench/evidence.md#phase-261-ringing-master-post-effects). Push, Undo and Redo preserve two independent delay histories across a gain. [Measured signal and admission limits](specs/csd-generation/evidence.md#phase-261-startup-delay-ownership) cover startup Opcode storage, bypass, first-boundary order and a fresh saved render. Arbitrary effects, transfers and other session owners remain separate checks.
- **262. Internal moves.** [262a](specs/project-editing/evidence.md#phase-262a-positioned-mixer-moves) adds one typed operation for effects and Sends. [Current audio protection](specs/desktop-workbench/evidence.md#phase-262a-audible-rack-protection) holds an incompatible relocation for Play. [262b](specs/desktop-workbench/evidence.md#phase-262b-mixer-drag-and-keyboard-moves) adds row drag and keyboard placement within and between chains, across Sends and between compatible strips. Live cross-strip relocation, moving a ringing delay across a Send and testing native drags across platforms remain open.
- **263. Insertion, removal and bypass.** [Master Post delay commands](specs/desktop-workbench/evidence.md#phase-263-adding-and-removing-a-running-delay) and [verified signal, refusal and retirement](specs/host-execution/evidence.md#phase-263-live-delay-adoption) cover a cold stereo delay, independent duplicates, paused bypass, fresh restoration and retained audio on exhaustion. [Measured library drops](specs/desktop-workbench/evidence.md#live-library-transfer-and-gain-handoff) include Undo and an independent second transfer. Qualify other processor families and test additional owners.
- **264a. Effect editing in a running mix.** [Confirm a private gain UDO](specs/desktop-workbench/evidence.md#phase-264-confirming-a-private-effect-edit) and [measure a held voice](specs/host-execution/evidence.md#phase-264-held-voice-and-private-effect-edits) across Undo, Redo, refusal and recovery on fixed and routed Score. Other opcode families, arbitrary initialization and installing new bindings remain open. See 264b for an existing writer.
- **264b. Automation and manual control.** [Confirmed handoff](specs/desktop-workbench/evidence.md#phase-264b-confirmed-automation-handoff) covers an already installed Master Post knob, refusal, stale previews, gate ordering and safe repeat. [Audible handoff](specs/desktop-workbench/evidence.md#live-library-transfer-and-gain-handoff) covers a one-point hold on the fixed rack. Verify multipoint curves, routed handoff and broader binding changes separately.
- **265. Sends and Subchannels.** [Phase 265](specs/desktop-workbench/evidence.md#phase-265-moving-a-send-across-the-fader) moves a sole compiled source Send across its fader. The held path covers preview, cancel, retarget, bypass and Undo. [Subchannel checks](specs/host-execution/evidence.md#phase-265-send-and-subchannel-audio) distinguish retained ownership from fresh playback. [Phase 265b](specs/desktop-workbench/evidence.md#phase-265b-terminal-subchannel-removal) redirects the inputs of one eligible empty Subchannel to Master with [a single measured transition](specs/host-execution/evidence.md#phase-265b-terminal-subchannel-audio). Still open during Play are creating, copying and removing Send writers, multiple or cross-strip tap moves, creating Subchannels and broader removal including stateful Subchannels. Preserve parallel paths, gates, automation and meters. Reject invalid routes and feedback.
- **266. Strip lifecycle and mix controls.** [Assignment feedback and history](specs/desktop-workbench/evidence.md#phase-266a-compiled-assignments-during-playback) and [held and later notes](specs/host-execution/evidence.md#phase-266-compiled-strip-ownership) cover renumber, disable, removal and replacement under the old number. [Two-tap levels and meters](specs/desktop-workbench/evidence.md#phase-266b-fader-and-pan-attribution) cover routed fader gestures and fixed-route panning. Still open are dynamic assignment and Track creation and removal for future attacks, combined live routing and panning, additional shared writers, linked solo and settings coverage.
- **267. Whole-session acceptance.** [Shared Mixer transitions](specs/desktop-workbench/evidence.md#phase-267-shared-mixer-transitions) cover powered and on-demand launcher sessions, Score joins, selective return, idle, managed MIDI, Blue Live, preview, rapid Undo and Redo, stale work, simulated device loss, held-key capacity and worker retirement. Compare both channels against an independent sample calculation and separately render the saved Score. Complete automatic project-open power and last-use lifetime behavior, all Render on Play profiles, broader dynamic changes on the shared rack, transition deadlines, actual device loss and platform checks separately.

Use independently reviewed OpenSpec changes for each verifiable slice. Require keyboard and pointer tests, matched visual evidence when controls change and captured audio for each audible claim. Carry the same deterministic exercise through later phases. Keep platform, physical device and listening results separate from simulated or null-output measurements.

#### Remaining dynamic Mixer work

Use the [Electron gesture matrix](specs/desktop-workbench/live-mixer-gestures.md) as the acceptance list. Treat a missing check and an unsupported command separately. Preserve the last acknowledged sound on refusal, distinguish edits waiting for Play from audible edits and keep history independent of admission. Split these phases by verified capability where needed.

- **268. Adding Subchannels and Sends during playback.** [Portable route ownership](specs/csd-generation/evidence.md#phase-268-dynamic-mixer-route-ownership) and [captured host audio](specs/host-execution/evidence.md#phase-268-adding-subchannels-and-sends-during-playback) cover new buses from direct Master, parallel Sends, duplicate, move between strips, gates, removal, Undo and restoration on a held stereo source. Separate desktop activation and previews follow.
- **269. Score playback and Mixer commands.** [Desktop commands and held stereo playback](specs/desktop-workbench/evidence.md#phase-269-score-routing-commands) and [history classification](specs/project-editing/evidence.md#phase-269-mixer-history-classification) cover compatible empty-rack starts, Send creation, retarget, duplication, reordering, tap movement, disable, removal, admission barriers and recovery. Existing populated starts stay separate.
- **270. Control and meter ownership.** Bind Send previews, faders and meters to the acknowledged owner for new and restored strips. Reject stale writes and readback. Compare routed pan modes and Solo, including linked Tracks, with saved output.
  - **270a.** [Confirmed preview handles](specs/host-execution/evidence.md#phase-270a-confirmed-dynamic-mixer-controls) for Send amounts and new Subchannel levels. The host rejects stale, unconfirmed and out-of-range writes.
  - **270b.** [Desktop preview and cancellation](specs/desktop-workbench/evidence.md#phase-270b-previewing-new-subchannels-and-sends) on a held stereo Score, including removal, Undo and stale release.
  - **270c.** [Meter ownership](specs/host-execution/evidence.md#phase-270c-subchannel-meter-ownership) and [desktop display](specs/desktop-workbench/evidence.md#phase-270c-subchannel-peak-display) cover a Subchannel added during Play, removed and restored.
  - **270d.** [Compiled panners](specs/desktop-workbench/evidence.md#phase-270d-panning-through-a-route-change) retain stereo behavior through route changes, constrained fallback and mute refusal.
  - **270e.** [Balance on new Subchannels](specs/desktop-workbench/evidence.md#phase-270e-balance-during-playback) includes preview, cancel, history and independent Pre and Post Sends. New Stereo and Dual Pan strips need another Play as in Electron.
  - **270t.** [Subchannel naming](specs/desktop-workbench/evidence.md#phase-270t-subchannel-naming) covers main outputs and Send destinations without changing authored names or wire messages.
- **271. Effects throughout the graph.** Move warm processors across Sends and strips with their private state intact. Qualify cold insertion, bypass, duplicate, retirement, UDO and automation changes separately. Measure the state of a ringing effect and each path, including refusal and recovery.
  - **271a.** [Retained delay](specs/host-execution/evidence.md#phase-271a-retained-delay-transfer) moves through Master, source and Subchannel taps on the opt-in host path.
  - **271b.** [Running Score](specs/desktop-workbench/evidence.md#phase-271b-score-delay-transfers) covers transfer, Undo, Redo and fallback before admission.
  - **271c.** [Bypass after transfer](specs/host-execution/evidence.md#phase-271c-bypass-and-recovery) covers paused delay memory and recovery after rejected or delayed edits.
  - **271d.** [New inserts on the host](specs/host-execution/evidence.md#phase-271d-installed-processor-audio) support unbound stereo lanes and a private delay at ordered Pre and Post sites.
  - **271e.** [Score insert editing](specs/desktop-workbench/evidence.md#phase-271e-score-insert-editing) covers stereo trims added, moved across Sends and independently bypassed, removed and restored on new Subchannels during playback.
  - **271m.** [Mixer last](specs/csd-generation/evidence.md#phase-271m-mixer-execution-order) keeps sparse assignments in phase across realtime, disk and scheduled playback. Review any further runtime helper against the same rule.
  - **271f.** [Routed private gain](specs/host-execution/evidence.md#phase-271f-private-gain-edits-in-motion) updates one qualified local opcode on its confirmed stereo path, with measured coefficient ramps and rejection recovery.
  - **271g.** [A bound gain](specs/csd-generation/evidence.md#phase-271g-moving-a-bound-stereo-gain) keeps its control when moved across a Send or to a Subchannel. The original writer remains in charge until the new placement is confirmed.
- **272. Dynamic Orchestra and Track ingress.** Admit additions and removals for future notes independently of held voices. Protect named buses, assignment identities and same-number replacements. Cover automated and shared writers, live settings changes and conflicting references.
  - **272a.** [Scheduled Apply to Audio](specs/host-execution/evidence.md#phase-272a-scheduled-mixer-source-replacement) keeps one dry stereo GenericInstrument on its original fader and gate. The Mixer executes after every replacement voice.
  - **272b.** [Withdrawal and restoration](specs/host-execution/evidence.md#phase-272b-withdrawing-a-scheduled-assignment) preserve the original GenericInstrument owner and Mixer path through the last release, without applying pending source text.
  - **272c.** [Use, Remove and Undo](specs/desktop-workbench/evidence.md#phase-272c-scheduled-orchestra-edits-in-the-workbench) change future attacks on an eligible running Score. Test the original owner and the linked strip through an intervening incompatible edit.
- **273. Shared Project Audio.** Exercise these gestures in powered and on-demand sessions across Score, Clips, Blue Live, audition, managed MIDI and Render on Play choices. Test handoff, pending work, fault recovery, stop, retirement and re-entry. Keep device timing, platform checks and remaining processor families visible.

  - **273a.** [Compiler admission](specs/csd-generation/evidence.md#phase-273a-shared-mixer-startup-identity) ties a shared routing plan to the final Clips startup, its control catalog and its original meter and gate layouts.

  - **273b.** [Shared playback](specs/host-execution/evidence.md#phase-273b-shared-mixer-transactions) admits the parked launcher and Mixer on one engine and binds audition to the last completed route.

  - **273c.** [Clips and powered playback](specs/desktop-workbench/evidence.md#phase-273c-shared-mixer-handoff) adopt the confirmed shared routing plan, order startup mute ahead of level increases and keep the same writer when Score joins.

  - **273d.** [Shared Subchannel meters](specs/desktop-workbench/evidence.md#phase-273d-shared-subchannel-readings) follow confirmed owners and reject stale frames across layout changes and Undo.

  - **273e.** [Score-first playback](specs/desktop-workbench/evidence.md#phase-273e-score-starts-a-shared-mixer) can launch a Clip after an eligible Send change, retain the unaffected Track and return to Score. Preserve ordinary Score for unsupported layouts, release tails, time windows and local capacity limits.

  - **273f.** [Shared stereo inserts](specs/host-execution/evidence.md#phase-273f-shared-stereo-insert-transitions) can cross a Send, bypass and return through history while a Clip is held. Qualify real processor state and control dependencies separately.

  - **273g.** [Shared voice checks](specs/desktop-workbench/evidence.md#phase-273g-shared-voices-across-mixer-edits) use simulated MIDI input, preview and Blue Live on the same pass with Clips. Check release, Undo, Redo, retirement and replay.

- **273.5. Mixer and launcher test organization.** The [suite extraction](specs/rust-development/evidence.md#phase-2735-mixer-and-launcher-test-organization) retains the test names, behavior-based children, relative fixtures, visibility and opt-in filters. Silent Clips captures allocate independent directories. See also the [Phase 217 engineering audit](specs/rust-development/evidence.md).

#### Live controls after the routing changes

- **274.** [Restoring Balance on a new Subchannel](specs/csd-generation/evidence.md#phase-274-recovering-live-balance) applies the current position even with retained Stereo Pan width and Dual Pan coordinates. Those two modes still need replay.
- **275. Automation during an ordinary Score.** Follow a new Send from acknowledged manual control through curve assignment, edit and release. Check Undo and Redo, retained gates, refused writes and a continuous held note. Qualify host ownership, clock projection and the workbench in separate changes. Keep unconfirmed topology and shared sessions out of the initial scope.
  - **275p.** [Native automation handoff](specs/host-execution/evidence.md#phase-275p-preserving-held-route-automation) keeps a queued manual write from displacing an active curve at the next processing block. Clients can check this guarantee independently.
  - **275a.** [Host control ownership](specs/host-execution/evidence.md#phase-275a-automation-on-confirmed-mixer-controls) scopes automation to the current Send or Subchannel token and incarnation. Manual writes wait for a confirmed release.
  - **275b.** [Model projection](specs/csd-generation/evidence.md#phase-275b-projecting-a-new-send-on-the-score-clock) keeps the original range and tempo. It distinguishes a constant curve from a release and keeps previews separate from publishing a graph.
  - **275c.** [Score to engine delivery](specs/desktop-workbench/evidence.md#phase-275c-hearing-a-new-send-curve-without-restarting) follows one newly added Send through confirmed assignment, edits, gate refresh, Undo and release. A held stereo reference checks the sounding result.
- **276.** [Score clock and control identity](specs/csd-generation/evidence.md#phase-276-projecting-subchannel-level-and-balance-curves) qualify a new Subchannel’s level and Balance alongside a Send without lending a compiled control or permitting a graph change.
- **277.** [Independent live controls](specs/desktop-workbench/evidence.md#phase-277-hearing-level-and-balance-on-a-new-subchannel) follow point edits, gate changes, Undo and manual handback within a single held Score note.
- **278.** [Routing proposals](specs/csd-generation/evidence.md#phase-278-retaining-mixer-automation-attachments) preserve the exact control and its upstream processor path. Require host confirmation before publication.
- **279.** [Host admission](specs/host-execution/evidence.md#phase-279-confirming-curves-before-publishing-a-route) checks both the proposal’s required controls and every installed writer before acknowledging a new graph.
- **280.** [Parallel Score routes](specs/desktop-workbench/evidence.md#phase-280-keeping-score-curves-through-parallel-routing) keep the active level, Balance and Send on the same pass while another path is added, adjusted and undone.
- **281.** [Shared transport](specs/host-execution/evidence.md#phase-281-shared-transport-for-new-mixer-automation) drives new Mixer automation from project beats while a Clip sounds, including Score join, pause and relaunch.
- **282.** [Shared route projection](specs/csd-generation/evidence.md#phase-282-project-beats-for-shared-route-curves) retains authored point positions in the launcher while ordinary playback uses seconds relative to the pass.
- **283.** [Shared playback](specs/desktop-workbench/evidence.md#phase-283-hearing-shared-mixer-automation) applies Send and Subchannel level automation during a Clip, including Undo, Redo, Score join and manual handback.
- **284.** [Shared route proposals](specs/csd-generation/evidence.md#phase-284-shared-route-proposals-with-installed-automation) preserve each Send and Subchannel attachment under the exact launcher clock.
- **285.** [Shared parallel changes](specs/desktop-workbench/evidence.md#phase-285-parallel-sends-during-shared-playback) keep confirmed curves on a held Clip and guard rapid Undo, failed assignments and queued gates.
- **286.** [Saved route qualification](specs/csd-generation/evidence.md#phase-286-reopening-one-manual-send-on-the-launcher) retains a manual Pre or Post Send to one Subchannel with matching compiled owners and execution order.
- **287.** [Shared playback after reopen](specs/desktop-workbench/evidence.md#phase-287-restoring-saved-mixer-controls-in-shared-playback) follows saved Send and Subchannel controls, including startup edits, gate ordering and Undo on a held Clip.
- **288.** [Playing the Send editor](specs/desktop-workbench/evidence.md#phase-288-hearing-saved-send-gestures-from-the-desktop) verifies keyboard preview and Escape, release after a drag, Undo and Redo on a shared Score.
- **289.** [Paired saved Sends](specs/csd-generation/evidence.md#phase-289-reopening-pre-and-post-sends-together) retain independent amounts through preview, history and startup on one or two Subchannels.
- **290.** [Associated strips](specs/csd-generation/evidence.md#phase-290-resolving-a-renamed-instrument-strip) keep the original instrument binding across a display rename, history and a shared restart.
- **291.** [Two Orchestra instruments](specs/csd-generation/evidence.md#phase-291-two-independent-orchestra-sources) keep their own faders, gates and saved Sends even when their Mixer strips are reversed.
- **292.** [Track owners](specs/csd-generation/evidence.md#phase-292-track-voices-in-a-shared-mixer) keep control of a linked Mixer strip on their own or alongside an Orchestra voice.
- **293.** [Duplicate Send](specs/desktop-workbench/evidence.md#phase-293-duplicating-an-automated-send) keeps the assigned curve on its original path and starts the manual copy at the stored amount.
- **293a.** [Startup Send ports](specs/host-execution/evidence.md#phase-293a-automation-ports-on-startup-sends) give each retained Send a native automation target from the first routed plan.
- **293b.** [A saved manual Send](specs/host-execution/evidence.md#phase-293b-assigning-a-curve-to-a-saved-send) can take a curve during shared playback at its original site. Removing the curve restores its manual amount.
- **293c.** [A saved curve](specs/desktop-workbench/evidence.md#phase-293c-reopening-a-send-with-automation) can own a single Send before the first shared Clip starts, through a Score join and Clip refresh.
- **294.** [A saved stereo delay](specs/desktop-workbench/evidence.md#phase-294-compiled-subchannel-delay-controls) responds to the original Send, preview cancellation and bypass during a Clips-first run. Route changes need separate support.
- **294a.** [One stereo delay](specs/csd-generation/evidence.md#phase-294a-preparing-a-retained-subchannel-delay) can be prepared on Subchannel Pre for shared routing, keeping a single processor owner and Master last.
- **294b.** [The host verifies both delay tails](specs/host-execution/evidence.md#phase-294b-a-saved-delay-across-a-send-retarget) across an acknowledged retarget to Master at 44.1 and 48 kHz.
- **294c.** [Switch the saved Send](specs/desktop-workbench/evidence.md#phase-294c-switching-a-held-clip-between-the-saved-delay-and-master) during Clips-first playback and restore it through Undo. An unrecognized delay retains its compiled controls.
- **294d.** [Add and remove a second path](specs/desktop-workbench/evidence.md#phase-294d-a-parallel-send-alongside-a-saved-delay) without changing the existing Send or resetting its delay.
- **294e.** [Moving the original delay](specs/desktop-workbench/evidence.md#phase-294e-moving-a-retained-subchannel-delay) between Subchannel Pre and Master Post keeps its queued samples through Undo on one admitted Send path.
- **294f.** [Removing the original delay](specs/desktop-workbench/evidence.md#phase-294f-retiring-a-saved-subchannel-delay) retires its audio. Undo after that removal starts a fresh delay on the saved Subchannel.
- **Further live Mixer checks.** Verify Post row visibility at default dock height, larger source counts, handoff between a sounding Track in Score and a launched Clip, simultaneous curve and routing edits, saved processors and broader effect controls. See Electron’s `live-routing-workflow.integration.test.ts`, `live-routing-controls.integration.test.ts` and `live-mixer-playback.integration.test.ts`. Track Pan assignment in the Score chooser as an authoring extension. Electron also omits it. Treat additional panner coordinates, new Orchestra and Track owners, more processor families and Mixer enablement separately. Preserve the [gesture matrix](specs/desktop-workbench/live-mixer-gestures.md), the last confirmed sound and Mixer-last scheduling across each extension.

- **Saved Subchannel follow-ups.** Verify removal of the entire Subchannel with its attached Send, transfer after restoration, numeric controls, file-dependent processors and additional layouts with independent audio evidence.

#### Engineering follow-ups after the current Mixer work

Follow the [Phase 217 audit](specs/rust-development/evidence.md#phase-217-engineering-audit) with individually reviewed changes. Keep prior evidence and distinguish defensive hardening from observed failures.

- **295.** [Linked edits](specs/project-editing/evidence.md#phase-295-atomic-linked-mixer-edits) stage the channel list with its Arrangement or Track owner. A rejected step leaves Undo and Redo available.
- **296.** [Routing gates](specs/csd-generation/evidence.md#phase-296-exact-routing-gate-consumption) require the exact enabled Send and strip count for the new graph and updates to a confirmed graph.
- **297.** [BlueX7 generation checks](specs/csd-generation/evidence.md#phase-297-embedded-bluex7-voice-checks) cover the embedded voice, signature and actual generated adaptations alongside the TypeScript comparison.
- **298.** [The Clippy trial](specs/rust-development/evidence.md#phase-298-platform-lint-trial) records Apple silicon and Linux scope. Run the extra flags in Linux and Windows CI before enforcement. Resolve the separate Windows desktop and Linux AppImage failures on `e32039b50`.
- **299.** [Module locations](specs/rust-development/evidence.md#phase-299-module-paths-and-test-fixtures) follow Rust module lookup with one documented shared fixture exception.
- **300.** [Live tests and media import](specs/rust-development/evidence.md#phase-300-live-tests-and-media-folder-locking) preserve test filters and limit poison recovery to a stateless exclusion lock with revalidation. Mutable runtime state still fails closed.

### Dynamic Mixer parity after Phase 300

#### Live Mixer removal and processor lifetime

Use the [saved delay capture](../rust/crates/blue-host/tests/clips_launcher/routing/saved/delay.rs) and [routing owner tests](../rust/crates/blue-data/tests/shared_mixer_routing/delay.rs) from 294e–f. Start with a held Clip, a numeric Orchestra source, one enabled manual Post Send and one saved stereo delay on Subchannel Pre. Keep the same run, Clip phase, source and terminal Master. Compare both output lanes against the actual application frames. Distinguish the authored entry key, the processor token and the physical rack. Keep the last confirmed sound on a definitive refusal. A missing receipt requires exact native confirmation or retirement of the pass. Check each user action through project history, including savepoint, selection, Undo, Redo and a fresh playback comparison.

- **301.** [Native rapid Undo](specs/host-execution/evidence.md#phase-301-rapid-undo-during-delay-retirement) now covers restoration at 64 and 448 frames during the fade and 576 frames after removal. The settled Clip and simulated Workbench checks remain separate.
- **302.** [Native rack exhaustion](specs/host-execution/evidence.md#phase-302-native-processor-capacity-and-recovery) now covers a full sixteen-rack bank, including one bypassed owner and one draining slot, refusal up to completion of the expiry block, cancellation and explicit recovery. Desktop entry limits are unchanged.
- **302a.** [The host and desktop refusal tests](specs/desktop-workbench/evidence.md#phase-302a-recover-from-a-refused-delay-restoration) keep the confirmed dry rack and manual controls working. The authored Undo survives refusal. Returning to the confirmed state allows a deliberate retry. These are controlled replies, separate from 302’s real rack limits.
- **303.** [A restored delay](specs/desktop-workbench/evidence.md#phase-303-moving-a-restored-delay) can move to Master Post and back after the previous owner retires, retaining its new processor and queued stereo echoes. The full strip deletion and wider gestures below now depend on the shared execution architecture.

#### Shared Mixer architecture before additional gestures

Phases 303a–303f establish the shared execution model for the qualified profiles. Apply their owner and order checks to 304–323. Keep the 301–303 measurements of retirement, refusal and movement as regression checks. Avoid adding a route or processor branch for an individual example. The [gesture matrix](specs/desktop-workbench/live-mixer-gestures.md#shared-execution-model) distinguishes each supported combination and its evidence.

- **303a.** [Indexed startup execution](specs/csd-generation/evidence.md#phase-303a-indexed-startup-processing) now initializes each eligible enabled Opcode once. Pre and Post sites dispatch by the confirmed token, preserving state, controls, Send order and Master last. New processors retain their separate installation path.
- **303b.** [Processor capacity](specs/host-execution/evidence.md#phase-303b-independent-processor-capacity) uses the logical effect range below Send tokens. At startup, 5 and 48 effects are covered by real stereo checks. Runtime installation has a separate sixteen-position bank, cumulative compiler limits and atomic refusal.
- **303c.** [Ordered processor placement](specs/csd-generation/evidence.md#phase-303c-ordered-processor-placement) preserves memory when a qualified processor moves between Score strips or across a Send. A copy or restoration after removal starts fresh. Master stays last. The first Send drag uses admitted handles. Shared playback follows in 303e–303f.
- **303d.** [Runtime storage experiment](specs/host-execution/evidence.md#phase-303d-runtime-storage-experiment) — Both fixed test banks passed bounded stereo and ownership checks. Both exceeded the simulated time budget during the first series. A second series on a newer runtime stayed within budget. Retain sixteen simultaneous live installations. Runtime growth and concurrent compilation need separate qualification.

- **303e.** [Shared row construction](specs/host-execution/evidence.md#phase-303e-shared-mixer-row-materialization) resolves installation tokens by owner and interleaves them with Sends at the same positions for Score, shared playback and receipt recovery. Writer eligibility remains specific to each profile.
- **303f.** [Shared startup placement](specs/csd-generation/evidence.md#phase-303f-shared-startup-placement) — Shared playback now emits the qualified delay from the same ordered sites as Score. The existing writer and automation rules still govern later edits. Whole Subchannel removal follows.

#### Subchannel deletion after the shared architecture

Compare complete graphs around removal and restoration. Retire only the owners on the deleted strip. Build surviving rows and validate recovered rows with the same physical placement code. Restore authored keys with fresh runtime incarnations. Keep stereo measurements, gates and stale callbacks separate. Use the shared saved-delay case as a regression check while expanding ordinary Score routing.

- **304.** [Remove a sounding Subchannel](specs/desktop-workbench/evidence.md#phase-304-removing-a-sounding-subchannel) during shared playback with one enabled saved Pre delay and one incoming Post Send. The Send switches to Master. Undo restores the routing with fresh delay and meter state. More complex graphs follow in 304a and 304b.
- **304a.** [Preserve Sends across Score Subchannel removal](specs/host-execution/evidence.md#phase-304a-subchannel-send-and-output-ownership) during playback and after reopen. Verify main output, Pre, Post, disabled and outgoing Sends separately and together. Preserve fixed routing for cascaded main outputs.
- **304b.** [Validate ordered Subchannel removal](specs/csd-generation/evidence.md#phase-304b-ordered-score-processor-removal) for manual Score through a saved gain, live stereo delay, two Post Sends, independent survivors and typed history. See 304c for the corresponding host and audio checks.
- **304c.** [Retire and restore ordered Score processors](specs/host-execution/evidence.md#phase-304c-ordered-score-processor-retirement) in the same revision as their Subchannel and both incoming Post Sends. The saved gain returns bypassed. The new delay starts clean and keeps its memory when the gain is enabled. Shared sessions, other definitions and automation need separate qualification.

#### Live effects after the saved delay

Use the [gesture matrix](specs/desktop-workbench/live-mixer-gestures.md) for each increment. Keep the Phase 294e–f checks for one saved delay separate from general insert support. Record a proposed test as open until it runs. Split each phase by processor, control and playback profile so one passing case cannot qualify a family.

- **305.** [Copy and move a sounding effect](specs/desktop-workbench/evidence.md#phase-305-paste-into-occupied-score-chains) in occupied Score Pre and Post chains. Keep the saved Master delay running, preserve the copy across moves and reset its processing state on Redo of Paste.
- **305b.** [Paste ordered project entries](specs/project-editing/evidence.md#phase-305b-ordered-mixer-entry-paste) using one validated, reversible Rust, WASM or JavaScript edit. Validate projected writer order and opcode bindings before allocating an ID. Live delivery and desktop gestures are separate.
- **305c.** [Publish a mixed paste on Score](specs/host-execution/evidence.md#phase-305c-grouped-score-paste-publication) with one complete ordered receipt for each Paste, Undo and Redo. Preserve retained memory and reject partial confirmation. The group uses the typed project command.
- **305d.** [Create, drop, duplicate and cut effects](specs/desktop-workbench/evidence.md#phase-305d-occupied-score-effect-authoring) during ordinary Score on occupied Pre and Post chains. Verify Cancel, selection, the history branch, settled Undo and Redo, Save and reopen.
- **305e.** [Activate an effect before first input](specs/desktop-workbench/evidence.md#phase-305e-effects-on-silent-subchannels) on a silent Subchannel, add a Pre or Post Send, bypass and resume the copy while the direct path continues.
- **305f.** [Recognize a dependent move and group](specs/project-editing/evidence.md#phase-305f-ordered-mixer-dependency-proof) across consecutive project edits. Verify the original revision and runtime identities before making a read-only move available. The next change owns audio publication.
- **305f2.** [Release a pending move before the group](specs/host-execution/evidence.md#phase-305f2-release-ordered-mixer-dependencies) after removing a locally unavailable effect. Ordinary Score proof includes exact receipts, negative controls, history and stereo capture. Correction and independent edits remain separate.
- **305f3.** [Identify an explicit correction](specs/project-editing/evidence.md#phase-305f3-prove-explicit-mixer-correction) of the exact excluded insert and reconstruct both earlier placements with its corrected definition. Delivery is separate.
- **305f4.** [Apply an explicit correction in order](specs/host-execution/evidence.md#phase-305f4-release-after-explicit-mixer-correction) during ordinary Score playback. Verify the corrected insert, the cross-strip move and the group without restarting playback.
- **305f5.** [Project a disjoint effect paste](specs/project-editing/evidence.md#phase-305f5-independent-mixer-placement-proof) without publishing a pending Mixer group. Carry the new identity through both resolution paths. The desktop owns confirmation and remaining refusal checks.
- **305f6.** [Publish an independent paste](specs/host-execution/evidence.md#phase-305f6-independent-insertion-during-blocked-score-edits) during an ordinary Score pass while three locally blocked Mixer edits wait. Removal and correction preserve the inserted sound. Native refusals and additional interleavings follow.
- **305f7.** [Refuse unchanged failed descriptors](specs/host-execution/evidence.md#phase-305f7-refused-mixer-insertion-boundary) in later full submissions and retain confirmed Send controls. Scripted peer evidence only.
- **305f8.** [Retain sound through two native failures](specs/host-execution/evidence.md#phase-305f8-sound-during-native-mixer-rejection) with an existing processor, then adopt a fresh insertion. Native refusal alone does not confer repair authority.
- **305f9.** [Prove the removal of a waiting processor](specs/project-editing/evidence.md#phase-305f9-superseded-mixer-moves) when two enabled processors move ahead of one locally excluded Post append.
- **305f10.** [Cut or remove a waiting mover](specs/host-execution/evidence.md#phase-305f10-deliver-superseding-mixer-removal) on a managed Score pass. An unavailable Post paste and the surviving move remain pending until resolution.
- **305f11.** [Replayed a settled removal](specs/host-execution/evidence.md#phase-305f11-replay-a-pending-mixer-removal) through Undo and Redo while earlier moves wait. Rapid interruption, resolution after earlier independent changes and attribution of native rejections remain separate checks.
- **305g.** [Insert before an existing Mixer entry](specs/project-editing/evidence.md#phase-305g-before-row-mixer-insertion) by stable identity in the portable model, with equivalent intent for an interior gap addressed from either side.
- **305g2.** [Drop a Library effect on either edge](specs/desktop-workbench/evidence.md#phase-305g2-mixer-library-drop-targets) of an existing Mixer row. The same edge geometry drives internal moves. Use the focused chain menu or Shift with the platform Paste shortcut to insert before the selection.
- **305h.** [Keep Mixer visible during deferral](specs/desktop-workbench/evidence.md#phase-305h-keep-the-mixer-visible) and retain independent Output diagnostics. The row menu now works without reselecting Mixer.
- **306a.** [Installed a manual stereo gain](specs/host-execution/evidence.md#phase-306a-install-a-manual-mixer-gain) on Master Post in an empty ordinary Score rack. Committed changes and Undo reach the same processor. Next, prove scoped numeric preview before integrating interface gestures.
- **306b.** [Host preview and rollback](specs/host-execution/evidence.md#phase-306b-preview-an-installed-mixer-gain) for a single installed manual gain. Older engines keep committed updates. The integrated desktop drag is a separate proof.
- **306c.** [Hear the installed gain](specs/desktop-workbench/evidence.md#phase-306c-hear-installed-gain-gestures) in a detached effect interface during an ordinary Score pass. Escape restores the confirmed value. Release commits one edit and Undo restores the sound.
- **306d.** [Stage multiple numeric writes atomically](specs/host-execution/evidence.md#phase-306d-stage-mixer-numeric-batches) under one Mixer preparation. Preflight each processor's actual bindings and cancel the whole batch on a confirmed refusal.
- **306e.** [Control independently installed gains](specs/host-execution/evidence.md#phase-306e-control-independent-installed-gains) on Master Post. Desktop Duplicate and two detached interfaces preserve ownership. Measured the simultaneous ramps on a sibling edit.
- **306f.** [Install a two-knob stereo gain](specs/host-execution/evidence.md#phase-306f-install-independent-stereo-gain-ports) on Master Post and control left and right independently. One processor carries both ordered bindings. Measured initial values, displaced previews, handoff and Undo.
- **306g.** [Move installed manual gains across Sends](specs/host-execution/evidence.md#phase-306g-move-installed-gains-across-sends) on an ordinary empty-start Score. Source Pre and Master Post share the existing processor and both controls. Confirmed direct Paste, moving across a Send, preview after the move, Undo and Redo.
- **306h.** [Two saved effects with matching widget IDs](specs/csd-generation/evidence.md#phase-306h-check-saved-mixer-widget-ownership) keep separate compiled control channels after canonical reload. Preview, edits and replay target only the selected effect.
- **306. Numeric controls on newly installed effects.** The [moving bound gain](specs/csd-generation/evidence.md#phase-271g-moving-a-bound-stereo-gain) starts with a compiled writer. Phases 306a–h cover the new gain’s initial values, independent controls, Duplicate, Paste, saved widget IDs, detached gestures, bypass, re-enable and movement across a Pre Send. Extend the gesture checks to other interface owners. Reconcile edits during preparation, delayed receipts, refused writes and project replacement against the confirmed effect, definition and parameter bindings. Measure each control and the unchanged sibling. Compare [Electron binding recovery](../packages/blue-app/src/main/live-mixer-reconciliation.test.ts#L639) and [scheduled Score rebinding](../packages/blue-app/src/main/live-routing-bindings.test.ts#L111).
- **307a.** [Measured a moved startup gain](specs/desktop-workbench/evidence.md#phase-307a-verify-moved-gain-automation) on a multipoint curve during ordinary Score playback. Undo hands the gain back to manual control, then restores the saved placement. This verifies settled windows at 60 BPM.
- **307b.** [Project an inserted gain’s automation](specs/csd-generation/evidence.md#phase-307b-project-inserted-gain-automation) with the original Score clock and identify its new owner. The projection is separate from admission. A nonzero start and a tempo step match the fresh compiler.
- **307c.** [Native seconds-clock adoption](specs/host-execution/evidence.md#phase-307c-measure-inserted-gain-adoption) verified for a staged linear control in two direct-admission fixtures. Host rollback and production admission are covered in 307e.
- **307d.** [First-block evaluation after retirement pressure](specs/host-execution/evidence.md#phase-307d-verify-automation-publication-after-retirement-pressure) verified with a serialized native automation batch and a changed binding generation.
- **307e.** [Stage an inserted automated gain](specs/host-execution/evidence.md#phase-307e-stage-an-automated-gain-on-the-running-score) on the ordinary Score host. Verified the production admission fade, rollback, distinct logical channels, and rejection of stale or reserved owners on macOS.
- **307f.** [Paste an automated gain during Score playback](specs/desktop-workbench/evidence.md#phase-307f-deliver-an-automated-gain-from-the-desktop) on the unchanged eligible graph. Measured Master Post and its immediate Undo and Redo on the desktop. The pass retains one qualifying paste for live Redo.
- **307g.** [Update an inserted gain curve in place](specs/host-execution/evidence.md#phase-307g-replace-the-confirmed-inserted-gain-curve) on the ordinary Score host. Both a moving and a completed curve changed on a single stereo block and Undo restored each on the same clock.
- **307g2.** [Edit an inserted gain on the running Score](specs/desktop-workbench/evidence.md#phase-307g2-edit-the-sounding-inserted-gain-curve). Confirmed automatic controls follow point edits and Undo/Redo without restarting. Keep mute and independent level qualification in 307g3.
- **307g3.** [Keep independent switches and levels](specs/host-execution/evidence.md#phase-307g3-retain-independent-switches-and-levels-across-gain-edits) during point edits on a confirmed Score gain. Muted edits stay silent and a later edit and Undo preserve the source fader.
- **307h1.** [Measure automatic and manual gain transitions](specs/host-execution/evidence.md#phase-307h1-measure-automatic-and-manual-gain-transitions). Native paired definitions on one held processor preserved stereo timing on a 480-sample ramp and returned to the elapsed curve. This is a test fixture only.
- **307h2.** [Reserve gain and mode together](specs/host-execution/evidence.md#phase-307h2-reserve-paired-automatic-gain-controls) for an automated insert. Two private ports are staged in one batch. Withdrawal failure retires the pass. Live manual release still needs its own proof.
- **307h3.** [Prove release to the authored gain](specs/csd-generation/evidence.md#phase-307h3-project-inserted-gain-release-and-restoration) with the original line retained. Validate Undo and Redo against the same owner, including newer requests that match the sounding mode. No audio write.
- **307h4.** [Publish the fixed amount and mode in one batch](specs/host-execution/evidence.md#phase-307h4-publish-the-inserted-gain-mode-and-value-together). A real ordinary Score capture verifies the ten millisecond ramp and elapsed restoration on the same processor. Desktop dispatch is separate.
- **307h5.** [Deliver Score automation removal and history](specs/desktop-workbench/evidence.md#phase-307h5-deliver-score-gain-release-and-restoration) to the installed processor. Confirmed stereo playback follows Remove, Undo and Redo while competing updates wait for the preceding receipt.
- **307h6.** [Change a released gain without toggling its mode](specs/host-execution/evidence.md#phase-307h6-update-a-released-private-gain-amount) on the serial host. Fixed amount, history and restoration passed a stereo capture. Desktop dispatch follows in 307h6b.
- **307h6b.** [Deliver committed knob changes and history](specs/desktop-workbench/evidence.md#phase-307h6b-deliver-released-gain-edits-during-playback) to the confirmed released gain. A detached knob and keyboard history drove the real engine. Conflicting pending controls can still defer the edit.
- **307h7a.** [Preview and restore one released private gain](specs/host-execution/evidence.md#phase-307h7a-preview-a-released-private-score-gain) on the serial worker. Matching commits preserve the sounding value. A stale routing or amount request cannot cancel the next gesture.
- **307h7b.** [Drag a released gain in its detached window](specs/desktop-workbench/evidence.md#phase-307h7b-drag-a-released-private-score-gain). Held motion and Escape leave history alone. A committed gain consumes the current preview, including when superseded before delivery.
- **307h. Manual handback.** Phases 307h1–307h7b cover a single eligible gain in ordinary Score playback. The held Master Post capture covers preview, cancellation and keyboard history. Other controls and shared playback remain under 307.
- **307i.** [Follow existing STEP lines on inserted Score gains](specs/host-execution/evidence.md#phase-307i-follow-authored-steps-on-inserted-score-gains). Projection, point changes, history and restoration use the elapsed step. The test includes an exact and an off-block change.
- **307j.** [Preserve safe decimal grids on inserted gains](specs/host-execution/evidence.md#phase-307j-quantize-inserted-gains-on-the-score-clock). The ordinary Score writer carries the exact automated resolution through point edits and restoration. A released knob stays continuous. Non-dividing grids and unsupported tempo splits still require replay.
- **307k.** [Measure automation after a nonzero Score start](specs/host-execution/evidence.md#phase-307k-follow-inserted-gains-after-a-score-cut). Both stereo lanes follow a quarter-beat cut through adoption, reversal, manual control and restoration. Changing the start invalidates the old release request.
- **307l.** [Initial gain placement across Pre and Post](specs/csd-generation/evidence.md#phase-307l-insert-an-automated-gain-on-eligible-pre-and-post-chains). A qualified ordinary Score can accept the single automated gain on a Source, Subchannel or Master. Send order is audible. Moving an already automated writer to another site still needs replay.
- **307m.** [Shared gain clock](specs/csd-generation/evidence.md#phase-307m-bind-shared-inserted-gain-automation-to-project-beats) preserves project beats for one eligible Master Post paste in the portable model. Host delivery follows in 307n.
- **307n.** [Shared host delivery](specs/host-execution/evidence.md#phase-307n-stage-a-shared-automated-gain-on-the-launcher) installs and retires the private pair for one eligible Master Post gain. A silent stereo capture verifies paste, Undo, restoration, pause, resume with a new attack, park and relaunch. Desktop admission follows in 307o.
- **307o.** [Shared desktop paste](specs/desktop-workbench/evidence.md#phase-307o-paste-a-shared-gain-during-score-and-clips-playback) admits one eligible automated Master Post gain in the active launcher. A held Clip follows the project clock through Undo and Redo. Simulations cover refusal, queued switches, incompatible edits and retired sessions. Ordinary loops remain separate.
- **307p.** [Quantized relaunch](specs/host-execution/evidence.md#phase-307p-check-shared-gain-after-stop-all-clips-and-relaunch) verifies Stop All Clips at beat two and the next Clip at beat three. The running Score and gain owner persist. A saved range is a separate clock test.
- **307q.** [Saved Score range](specs/host-execution/evidence.md#phase-307q-follow-a-saved-loop-with-an-inserted-gain) keeps a shared gain on the wrapped Score beat. The Clip retains its own phase. Host capture includes a separate Score tone and Undo and Redo. Desktop capture covers two wraps after powering the launcher.
- **307r.** [Shared transport seek](specs/host-execution/evidence.md#phase-307r-follow-an-inserted-gain-through-shared-score-seeks) verified on the host. The pasted gain follows the first block in each direction and the held Clip retains its phase.
- **307. Effect automation at the current beat.** [Phase 264b](specs/desktop-workbench/evidence.md#phase-264b-confirmed-automation-handoff) includes simulated receipts and the [fixed Score capture](specs/desktop-workbench/evidence.md#live-library-transfer-and-gain-handoff) measures one point. The moved startup gain is covered for settled ordinary playback in 307a. Finish reassignment and broader processor and site coverage after the single-gain checks. Check continuous and stepped values, competing previews, rejected assignment or handback and stale updates. Verify the first applied block and later points through seek, pause, loop, parked audio, Stop All Clips and quantized relaunch. Compare [Electron automation trials](../packages/blue-app/src/main/live-mixer-playback.integration.test.ts#L112) and [clock evidence](../specs/130-live-mixer-effects/quickstart.md#local-stock-integration-results).
- **307s. Ordinary Score loops.** Reconcile confirmed edits when an ordinary loop starts another engine pass. Keep dynamic edits unavailable there until restart, stale receipts and first-block audio are verified. Shared transport evidence covers a continuing session only.
- **308. Processor definitions and dependencies.** Extend the [private scalar UDO](specs/csd-generation/evidence.md#phase-271f-portable-gain-qualification) in separate steps for installing a filter with an embedded UDO, confirming a changed definition and qualifying other stateful families. Verify macro precedence, private name collisions, dependencies, cancelled drafts and stale compilation. Refuse missing opcodes, invalid initialization and unsafe side effects before publication. Keep the previous mix, explain how to correct the edit and verify recovery without an unrelated gesture applying it. Compare [Electron filter preparation](../packages/blue-app/src/main/live-mixer-playback.integration.test.ts#L699) and [macro overrides](../packages/blue-app/src/main/live-mixer-macros.integration.test.ts#L44). Record which definitions still need Play.
- **308a.** [One private low-pass filter](specs/csd-generation/evidence.md#phase-308a-install-a-private-low-pass-on-master-post) on Master Post in an empty ordered Score pass. The left channel follows an 800 Hz filter and the right stays dry through refusal, removal and restoration.
- **308b.** [An unused Subchannel](specs/desktop-workbench/evidence.md#phase-308b-keep-an-unused-subchannel-eligible-for-live-processing) keeps a directly routed, empty Score eligible for live inserts. Master stays last. Existing Post Send and cascaded output paths are unchanged.
- **308c.** [Confirmed filter edits](specs/csd-generation/evidence.md#phase-308c-replace-one-confirmed-private-filter-cutoff) replace only a literal cutoff on the same qualified Master Post filter. Refusal retains the previous mix. Stereo capture covers settled changes and a native fixture covers overlapping fades.
- **308d.** [Stock pi gain](specs/csd-generation/evidence.md#phase-308d-resolve-a-stock-mixer-constant-at-preparation) resolves a fixed token in Blue Engine for one Master Pre insert. Captured both lanes through Undo and Redo. Panning and keeping an unproven sibling remain open.
- **308e.** [Numeric startup definition](specs/csd-generation/evidence.md#phase-308e-bind-the-stock-constant-to-the-running-orchestra) supports one positive literal M_PI definition in Global Orchestra. Verified the value across save and reopen, refusal of edits to that source, manual Send retargeting and Undo with Master last.
- **308f.** [A private filter and a numeric macro](specs/csd-generation/evidence.md#phase-308f-separate-a-filter-opcode-from-a-same-named-macro) may share one name on Master Post. Captured both lanes through insertion, refusal, removal and restoration. Scaled cutoff edits wait for Play.
- **308g.** [Direct stereo low-pass](specs/csd-generation/evidence.md#phase-308g-keep-two-filter-lanes-independent-through-ordered-moves) supports an ordinary ordered Score insert with distinct cutoffs. Both filter memories survive moving between Master Pre and Source Post. Shared and non-cold passes defer the insert.
- **309. String controls and sample files.** First verify [file-selector values alongside numeric controls](../packages/blue-app/src/main/live-mixer-playback.integration.test.ts#L2834) with two independent copies, moves, late or lost receipts, rejected writes and history. Then exercise [actual sample reads](../packages/blue-app/src/main/live-mixer-playback.integration.test.ts#L1773) with disposable authorized files. Check path quoting, replacement, denied or missing media, correction and cancellation. Project text cannot grant access. Verify the chosen sample in captured audio, preserve the prior sound on failure and release readers on teardown. A string comparison alone proves no file access.
- **309a.** [Native selector and gain](specs/host-execution/evidence.md#phase-309a-verify-scoped-selector-and-gain-publication-in-the-native-mixer) change together on a retained processor. Silent Csound verifies cancellation, a later untouched publication, stale rejection and an independent peer. Rust integration follows separately.
- **309b.** [One live selector and gain](specs/host-execution/evidence.md#phase-309b-change-a-live-selector-and-gain-in-one-ordinary-score) now change together on an eligible Master Pre insert. A saved comparison uses a quoted literal and waits for the next Play. Independent copies, moves, recovery and actual media remain separate.
- **309c.** [Independent selector copies](specs/host-execution/evidence.md#phase-309c-keep-two-live-selector-copies-independent) use separate labels, gains and control slots. The held Score capture covers duplicate, move from Master Pre to Master Post, Undo, Redo, two paired updates, removal and restoration. Broader layouts, control families and actual sample reads remain open.
- **309d.** [Selector receipt recovery](specs/host-execution/evidence.md#phase-309d-verify-live-selector-publication-recovery) now has a scripted host session check. An exact snapshot authorizes the new preview. Conflicting scope retires the session. Real network loss and sample reads stay separate.
- **309e.** [Horizontal gain sliders](specs/host-execution/evidence.md#phase-309e-bind-a-horizontal-slider-to-a-live-selector) use the authored slider step alongside the inert selector. Verify pointer interaction separately. The next changes cover actual WAVs and explicit grants.
- **309f.** [Native sample readers](specs/host-execution/evidence.md#phase-309f-verify-a-private-sample-reader-in-the-ordered-mixer) played two controlled WAVs in succession through reusable Instr and Opcode processing. Verify grants, source changes and desktop correction separately.
- **309g.** [Grant-bound sample capture](specs/host-execution/evidence.md#phase-309g-capture-a-grant-bound-mixer-sample) verifies one immutable mono WAV and rechecks it against the original grant. Staging and playback of an edited project remain separate.
- **309h.** [Typed sample request](specs/host-execution/evidence.md#phase-309h-identify-a-live-sample-request-without-granting-access) recognizes the Master Pre reader independently of file authority. Live activation follows host staging.
- **309i.** [Private reader publication](specs/host-execution/evidence.md#phase-309i-stage-a-private-sample-for-live-mixer-publication) binds a verified mono recording to an ordinary dry Master Pre insertion, with confirmed cancellation and correction. GPUI grant delivery follows separately.
- **309j.** [Desktop sample paste](specs/desktop-workbench/evidence.md#phase-309j-apply-a-mixer-sample-during-ordinary-score-playback) carries a project-scoped audio grant into ordinary Score playback. A missing study WAV can be corrected with Undo, repair and Redo on the same pass. Saved startup, installed file changes and broader readers remain open.
- **310. Track panning, channel widths and playback profiles.** Qualify the first stereo insert on a mono-file Track with the panner switching on the adoption block. Separately prove matching four-channel Score processing and reject incompatible input or output widths with a specific correction. Check channel order, untouched lanes, gates, meters and Mixer-last scheduling. Compare [Electron profiles](../packages/blue-app/src/main/live-mixer-playback.integration.test.ts#L99), [width checks](../packages/blue-app/src/main/live-mixer-project.ts#L218) and [render comparisons](../packages/blue-app/src/main/live-mixer-parity.integration.test.ts#L248). Repeat applicable gestures on Orchestra and Track sources, Subchannels and Master across ordinary and scheduled Score, Clips and shared playback in both start orders. Include parked Always On, a coincident Clip switch and shared Blue Live or MIDI voices. Record unsupported combinations and missing evidence separately.

For each slice compare real input, typed history, save/reopen, engine receipts and timed PCM independently. Check the first eligible block, wrong-owner and late-change negative controls, held-note continuity and a fresh Disk render of the final project. Keep physical and platform evidence separate from silent captures. Preserve existing permissions and avoid introducing a new runtime helper.

#### Mixer gestures, routing and performance

Use the [gesture matrix](specs/desktop-workbench/live-mixer-gestures.md) and [Electron inventory](electron-parity.md). Keep processor lifetimes, effect definitions and broader effect controls in their own changes. Split each phase by independently verifiable capability. “Verify” marks an evidence gap. Extend behavior only where comparison demonstrates a gap.

- **310a.** [Verified mono Track panning](specs/csd-generation/evidence.md#phase-310a-switch-mono-track-panning-at-stereo-insertion) follows an ordinary Score stereo gain at Pre and Post through the final retirement block. Desktop admission and wider layouts remain separate.
- **310b.** [Mono Track inserts in GPUI](specs/desktop-workbench/evidence.md#phase-310b-play-verified-mono-track-inserts-on-the-desktop) preserve scheduled playback and the ordinary fallback. Controlled audio covers Post Paste, Undo and Redo. Dry Sends, Subchannel automation, Master Post and mute recovery have separate model checks.
- **310c.** [Dry four-channel routing](specs/csd-generation/evidence.md#phase-310c-keep-all-four-lanes-through-ordinary-mixer-routing) carries all four independent signals through an existing Subchannel, mute and both reversals in one ordinary Score pass. Processor admission and desktop selection remain separate.
- **310d.** [Four-channel desktop delivery](specs/desktop-workbench/evidence.md#phase-310d-deliver-four-channel-score-routes-on-the-desktop) keeps all four Master lanes through a live main output change, Undo, Redo and recovery from an incompatible insertion. Fixed routing preserves queued closures before gain increases.
- **310e.** [Four-channel Master Post insertion](specs/csd-generation/evidence.md#phase-310e-match-four-input-and-output-lanes-at-master-post) qualifies matching independent gains in an initially dry ordinary Score. Controlled PCM covers all four lanes through both 480-frame ramps. Saved startup, other sites, shared playback and automation remain open.
- **310f.** [Four-channel desktop insertion](specs/desktop-workbench/evidence.md#phase-310f-apply-four-channel-master-post-gains-from-the-desktop) checks the rejected stereo edit, Undo, matching insert, Undo and Redo, then saves, reopens and compares all four Disk channels. Fixed Mixer projection warnings stay with the strips. Saved rack startup is a separate capability.
- **310g.** [Saved four-channel Master Post processors](specs/csd-generation/evidence.md#phase-310g-restore-saved-four-channel-master-post-owners) start in the indexed bank with every saved owner enabled. A reopened pair keeps all four outputs during bypass, insertion and both reversals. Initially bypassed and unverified racks stay on stock playback.
- **310h.** [Reopened four-channel desktop playback](specs/desktop-workbench/evidence.md#phase-310h-reopen-and-edit-saved-four-channel-master-post-gains) verifies a saved pair through bypass, Undo, rejected stereo insertion, correction, third gain and Undo. A fresh bypassed rack uses ordinary playback.
- **310i.** [Scheduled mono Track insertion](specs/desktop-workbench/evidence.md#phase-310i-keep-the-scheduled-mono-track-writer-during-unsupported-edits) verifies continued dry sound during Paste, Undo and Redo, then processed stereo on ordinary replay. Live scheduled handoff remains open. Carry forward multi-source playback, shared start orders and coincident Clip transitions with 313–323.
- **311.** [Mixer visibility and focus](specs/desktop-workbench/evidence.md#phase-311-keep-mixer-chains-visible-and-focused) — Tab, Shift+Tab and row navigation reveal the target in the normal dock and detached Mixer. Matched macOS captures and constrained headless checks cover empty and populated Post, overflow and fixed Master. Native focus checks on other platforms remain open.
- **312. Mixer gestures.** The command, drag and measured playback checks are recorded in 312a–c below. The checks cover the existing controls and the supported shared Score setup. Hardware and native accessibility checks remain separate.
- **312a.** [Send commands](specs/desktop-workbench/evidence.md#phase-312a-verify-send-placement-and-keyboard-commands) — Add and Move placement, accessible selection, shortcuts, independent clipboard copies, text ownership and reversible history. Drag interruption and measured sound have separate checks.
- **312b.** [Interrupted Send drags](specs/desktop-workbench/evidence.md#phase-312b-cancel-or-reject-interrupted-send-moves) — Escape, deactivation and lost button protection before and after the threshold. Preserve drafts, clipboard, selection and redo. Isolate conflicting chain shortcuts to the moving Mixer.
- **312c.** [Live Pre and Post Send moves](specs/desktop-workbench/evidence.md#phase-312c-measure-live-send-tap-moves) — On one shared Score pass a −12 dB source changes the measured Send path through Move, Undo and Redo. Named silent captures verify the stereo correction at each engine receipt.
- **313. Larger shared graphs.** See 313a–b for source ownership, measured audio and the limits of each check. Multiple held Track voices during Score and Clip handoff remain in 317.
- **313a.** [Sparse Orchestra sources](specs/csd-generation/evidence.md#phase-313a-reopen-three-sparse-orchestra-sources) — Shared routing now binds eligible stereo writers by strip identity within the existing capacity. Reversed three-source playback measured. Full strip capacity checked at model level only.
- **313b.** [Linked Track writers](specs/csd-generation/evidence.md#phase-313b-preserve-multiple-linked-track-owners) — Multiple Track instruments retain their generated targets through reversed Mixer order and reload. Two simultaneous Clip voices measured. An invalid owner prevents updates to the shared graph until restored or replayed.
- **314. Saved routes.** See 314a–c for manual shared playback with multiple Sends, idle and nested Subchannels, and independent controls. Wider saved automation follows in 319.
- **314a.** [Ordered source Sends](specs/csd-generation/evidence.md#phase-314a-reopen-ordered-sends-on-a-shared-mixer-tap) — Shared playback can reopen multiple manual Pre or Post Sends per source. Repeated destinations, disabled entries, zero amounts and separate previews exercised on a held Clip. Ordinary Score startup still has its own limits.
- **314b.** [Main outputs through Subchannels](specs/csd-generation/evidence.md#phase-314b-reopen-shared-subchannel-output-paths) — Shared manual startup resolves acyclic output paths and idle strips. Slot capacity includes Master. Nested Sends follow separately.
- **314c.** [Nested Subchannel Sends](specs/csd-generation/evidence.md#phase-314c-reopen-nested-subchannel-sends-in-shared-playback) — Shared manual Pre and Post Sends can feed downstream Subchannels together with the main output. Verified dormant feedback refusal and a stereo Clips-first path. See 319 for saved automation.
- **315. Routing safety.** See 314c for dormant cycles, 315a for direct writers and Save As, and 315b for linked groups, fallback, restored control and meter ownership.
- **315a.** [Named writers and Save As](specs/desktop-workbench/evidence.md#phase-315a-protect-named-subchannel-writers-across-save-as) — Corrected source and project history can move ahead of installed audio. Verified authored reference rejection, a held named writer across Save As and a fresh performance from the saved copy.
- **315b.** [Restored routing owners](specs/csd-generation/evidence.md#phase-315b-keep-shared-routing-authority-with-the-restored-owner) — Linked Track groups survive label collisions after reload. A removed destination falls back to Master. Undo restores the parameter with a new running binding and retired previews stay fenced.
- **316. Changing sources.** Extend scheduled replacement and withdrawal to shared Apply to Audio, then insertion, disable, renumber, removal and number reuse. Preserve old releases and reroute only eligible new attacks. Prove Mixer-last ordering by same-block onset after every assignment change, including sparse numbers and generated Track writers. Add and remove a live Track owner, including its associated strip, while a second Track remains audible.
- **316a.** [Shared Orchestra preparation](specs/csd-generation/evidence.md#phase-316a-prepare-a-shared-instrument-for-explicit-audio-changes) covers a single numeric GenericInstrument on an eligible shared stereo Mixer. The public target stays stable and the private voices run before the Mixer.
- **316b.** [Shared voice adoption](specs/host-execution/evidence.md#phase-316b-apply-instrument-revisions-during-shared-playback) checks a held note, corrected next attack, refreshed launcher, managed input and independent audition against silent stereo capture.
- **316c.** [Clip-first Apply to Audio](specs/desktop-workbench/evidence.md#phase-316c-apply-a-genericinstrument-during-clip-playback) routes the selected GenericInstrument to its active shared session. Replaying a parked performance checks the committed and sounding bodies.
- **316d.** [Shared Orchestra banks](specs/csd-generation/evidence.md#phase-316d-prepare-multiple-shared-orchestra-voices) bind independent private voices to sparse public assignments and their actual Mixer strips.
- **316e.** [Independent instrument receipts](specs/host-execution/evidence.md#phase-316e-adopt-sparse-shared-voices-independently) maintain one ordered revision stream with a separate sounding version and rollback per public target.
- **316f.** [Selected voice Apply](specs/desktop-workbench/evidence.md#phase-316f-apply-individual-instruments-during-clip-playback) tracks each admitted instrument’s pending and sounding body, including across Undo and powered Scene relaunch.
- **316g.** [Shared withdrawal and restoration](specs/host-execution/evidence.md#phase-316g-withdraw-and-restore-a-shared-orchestra-assignment) retires one original assignment, lets held notes finish and restores the last confirmed body on Undo.
- **316h.** [Shared assignment retirement](specs/desktop-workbench/evidence.md#phase-316h-reconcile-shared-assignment-removal-and-restoration) keeps held notes through a compatible withdrawal. Undo validates the current Clip graph before the next attack.
- **316i.** [Apply after a Clip edit](specs/csd-generation/evidence.md#phase-316i-apply-an-instrument-after-compatible-clip-edits) checks the combination of a committed loop change and a subsequent instrument change against the actual shared playback clock.
- **316j.** [Reserved public numbers](specs/host-execution/evidence.md#phase-316j-move-a-shared-assignment-into-a-reserved-number) allow a qualified shared host to move an assignment and restore it. The bus and the last confirmed body belong to the stable assignment.
- **316k.** [Authored attacks after a move](specs/csd-generation/evidence.md#phase-316k-refresh-authored-clips-on-a-moved-assignment) validate a single document-backed Clip refresh against the original assignment. Automatic desktop renumbering, number reuse and live Track insertion and withdrawal remain open.
- **317.** [Embedded Track handoff](specs/desktop-workbench/evidence.md#phase-317-keep-embedded-track-audio-aligned-through-clip-handoff) checks both start orders, a second held source, routing before a reserved bar, Return, pause, wrap and powered replay.
- **318.** [Shared performance gestures](specs/desktop-workbench/evidence.md#phase-318-keep-shared-performance-gestures-on-the-confirmed-mixer) cover Blue Live, the Virtual Keyboard, simulated MIDI disconnect and Piano Roll previews. Audio-only and mixed Live scenes remain separate.
- **319.** [Paired Send startup](specs/csd-generation/evidence.md#phase-319-reopen-independent-shared-routing-curves) restores two independently assigned lines before the shared launcher sounds. A compiled Subchannel level has a separate admission path.
- **319b.** [Compiled Subchannel level](specs/host-execution/evidence.md#phase-319b-bind-saved-subchannel-level-to-the-shared-clock) follows the shared project beat before launch, in Clips-only playback, with Score and after Park. Edits to that line take effect at the next Project Audio start.
- **320.** [Queued routing points](specs/desktop-workbench/evidence.md#phase-320-coordinate-shared-routing-and-automation-edits) follow one retained automated owner through a confirmed independent routing change. Removing or reassigning the automated site itself still needs separate admission.
- **321.** [Shared panning](specs/desktop-workbench/evidence.md#phase-321-keep-shared-panning-through-routing-changes) qualifies a powered Clips-first path with compiled Stereo and Dual Pan settings plus live Balance on a new Subchannel. Broader live panner coordinates and Score pan assignment remain open.
- **322.** [Meter ownership and settings](specs/desktop-workbench/evidence.md#phase-322-distinguish-meter-readings-from-unavailable-shared-audio) distinguish fresh Master levels, measured Subchannel silence, disabled metering and teardown. Switching a profile changes display, while engine configuration changes wait for a new performance.
- **323.** [Cumulative Mixer playback](specs/desktop-workbench/evidence.md#phase-323-exercise-sustained-mixer-editing-and-recovery) exercises repeated Send moves and structural routing cycles at both rates across ordinary Score, shared Score, Clips and joined playback. The evidence distinguishes sample checks from device deadlines.

For each slice record actual gestures versus typed setup, one history action, cancellation, dirty state, save/reopen, rejected edits and confirmed restoration. Check adoption frame, attacks, phase, tails and session identity. Retain unsupported combinations in the matrix. Keep [physical audio, MIDI and platform checks](specs/rust-development/platforms.md) separate from simulated devices and silent captures.

### After Phase 323 — Build, test and installer performance

The [Phase 217 audit](specs/rust-development/evidence.md#phase-217-engineering-audit) informed this round. Each entry links to the measurements, retained coverage and decision. Timings remain opt-in. Run full applicable checks at integration boundaries.

- **324.** [Verification baseline](specs/rust-development/evidence.md#phase-324-verification-baseline) records two fresh desktop builds, repeated incremental and full checks, and the cost of comparable hosted jobs. Installer and platform failures remain recorded separately.
- **325.** [Desktop verification scope](specs/rust-development/evidence.md#phase-325-desktop-verification-scope) retains full default lint and builds, with the second lint scoped to the zoom binary and its matching dependency features.
- **326.** [Host integration linking](specs/rust-development/evidence.md#phase-326-host-integration-linking) groups seven playback suites. Keep process-sensitive suites and the explicitly located library peer separate.
- **327.** [Optional desktop tests](specs/rust-development/evidence.md#phase-327-optional-desktop-tests) retains existing opt-in commands and test discovery. Measured edit savings did not justify another integration build and lint graph.
- **328.** [Installer dependency reuse](specs/rust-development/evidence.md#phase-328-installer-dependency-reuse) keeps release-optimized, commit-specific macOS, Windows and Linux downloads on every covered push and PR. The client and Cargo reuse trials passed locally. Check new hosted installers and cache restores on subsequent runs.
- **329.** [Deterministic desktop tests](specs/rust-development/evidence.md#phase-329-deterministic-desktop-tests) uses real lock contention and a smaller dialog fixture. The full project, audio, process and zoom workflows stay covered.
- **330.** [Desktop library boundaries](specs/rust-development/evidence.md#phase-330-desktop-library-boundaries) keeps the current package after a render planner extraction trial. Isolated tests were faster but the full desktop still needed relinking.

### Before Phase 331 — Dock tab navigation

[Overflowing dock tabs](specs/desktop-workbench/evidence.md#overflowing-dock-tabs) in main and floating frames support directional hints, chevrons, wheel and trackpad browsing, keyboard reveal and end placement without a blank scrolling tail.

### Before Phase 331 — Dependency maintenance

1. [Refreshed the Csound editor grammar, HTTP client and build dependencies](specs/rust-development/evidence.md#pre-331-dependency-patches) with the existing TLS provider.
2. [Qualified GPUI Kit 1.2](specs/rust-development/evidence.md#pre-331-gpui-kit-12) locally for prompt defaults, keyboard navigation, composition and draft ownership.
3. [Coordinated WASM tooling and native storage](specs/rust-development/evidence.md#pre-331-native-storage-and-wasm). Keep Unicode normalization at 0.1.24 until shared search handles existing keys across client versions.

### Phase 331 — Compose from Welcome through reopen

[Phase 331](specs/desktop-workbench/evidence.md#phase-331-compose-with-automation-and-a-recording) extends the Phase 251a composition through Master volume automation and a trimmed Track recording. A saved project can now grant session audio access on its first Add AudioClip. The GPUI study checks history, saved XML and both generated profiles after a second reopen.

### Phase 332 — Exchange and hear the same composition

[Both directions](specs/desktop-workbench/evidence.md#phase-332-exchange-the-welcome-composition) preserve the exact Phase 331 XML and recording using typed receiving edits. [Phase 342](specs/desktop-workbench/evidence.md#phase-342-recording-boundaries) closes the 30-frame difference in offline PCM. [Ordinary render cancellation](specs/desktop-workbench/evidence.md#direct-render-cancellation-gap) now passes at the reference coordinator. Keep [paired progress views](changes/compare-exchanged-composition-audio/tasks.md) and the blocked Electron nested editor step open.

### Phases 333–339 — Playback, editing and migration

- **333. Project Audio lifetime.** [Always On during confirmed shared playback](specs/desktop-workbench/evidence.md#phase-333-adopt-confirmed-playback) retains managed input at Stop. Independent Score warming needs reusable output without reinitializing project code.
- **334. Dynamic Mixer.** [One manual and one automated Send](specs/csd-generation/evidence.md#phase-334-reopen-a-mixed-send-pair) can reopen on a shared engine. The [gesture matrix](specs/desktop-workbench/live-mixer-gestures.md) tracks remaining processor and instrument limits, shared automation and device checks. Keep held voices, independent Subchannel routing and Mixer-last execution.
- **335. Editor interaction.** [SoundFont drag and matched views](specs/desktop-workbench/evidence.md#phase-335-soundfont-inspection) checked. [Permission prompts and rows](specs/desktop-workbench/evidence.md#phase-335-permission-surfaces) compared on macOS. [Project Defaults](specs/desktop-workbench/evidence.md#phase-335-project-defaults), [MIDI import](specs/desktop-workbench/evidence.md#phase-335-midi-import-grouping) and [Csound fallback](specs/desktop-workbench/evidence.md#phase-335-csound-completion) compared. Continue typography, native menu and keyboard checks. Automate existing visual and interaction tasks where possible and keep physical focus and accessibility evidence separate.
- **336. Platform playback.** [Stock Csound checks](specs/rust-development/platforms.md#phase-336-native-audio-verification) passed on Windows, Linux and macOS, including Rust silent replay on Windows and the legacy Score fixture on Linux. Distinguish native CI execution, simulated devices and physical playback.
- **337. Long sessions.** [Tracked headless workloads and offline pairs](specs/rust-development/evidence.md#phase-337-workload-and-audio-diagnostics) leave installed timing, retained memory, presentation and physical audio open. [Stalled library and Blue Share work](specs/desktop-workbench/evidence.md#phase-337-drain-stalled-library-work) drained in isolated checks.
- **338. Recovery and rollback.** [Repository and project rollback](specs/rust-development/evidence.md#phase-338-disposable-rollback-rehearsal) verified on disposable copies. Repeat with installed clients, native titles, prompts and real media in an isolated account.
- **339. Release transition.** [Keep tester status](specs/rust-development/migration-readiness.md#phase-339-candidate-assessment). Qualify Windows audio, installed recovery, physical interaction and long sessions on one candidate before reconsidering release. Keep the default, archival and build tooling decisions separate.

### Parallel platform work

Continue this work alongside the numbered phases. Record results and outstanding checks in the [platform inventory](specs/rust-development/platforms.md). Keep these as independent changes so editor work can proceed while native runners or devices are unavailable.

1. Check the [configured Linux and Windows jobs](../.github/workflows/desktop-checks.yml) early. Fix build failures and verify the selected tests actually run on each system.
2. Prioritize Windows managed engine loopback TCP using the [engine references](#engine-references). Qualify startup, loss, stop/replay, child teardown, controls, meters and scheduling.
3. Qualify the integrated midir desktop path on physical devices. Check disconnect, rapid replug, held-note release, driver overrun and explicit reconnection through Rescan.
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
- **After Electron feature parity**, update the [changelog](../CHANGELOG.md) by [its guide](../docs/changelog.md) and update the READMEs, starting with the [root](../README.md), [desktop](../apps/blue/README.md), [Rust](../rust/README.md) and [engine](../native/blue-engine/README.md) ones. Cover what users of the Electron application will notice, new permissions and settings, and intentional differences. Remove statements about unfinished work that no longer hold.

## Desktop branch verification

[Native audio checks](specs/rust-development/evidence.md#rust-audio-in-branch-ci) run alongside desktop verification and installer builds. Inspect the three hosted results for the same revision, including the [installed engine check](specs/rust-development/platforms.md#installed-windows-loopback) after the Windows upload. Keep device and release checks separate.

### Phases 340–347 — Desktop source and remaining verification

- **340. [Desktop source](specs/rust-development/evidence.md#phase-340-desktop-source-move).** Moved the main desktop to [apps/blue](../apps/blue/README.md) with its tooling, export and packaging checks. Kept the executable, Cargo package identity, upgrade checks and existing settings.
- **341. [Windows file safety](specs/desktop-workbench/evidence.md#phase-341-check-windows-export-identities).** Native Windows CI passed the export replacement, sharing and [managed recording cleanup](specs/host-execution/evidence.md#phase-341-managed-recording-cleanup) cases on the runner volume.
- **342. [Render boundaries](specs/desktop-workbench/evidence.md#phase-342-recording-boundaries).** The original and edited exchanges match through the final sample. Replayed the historical direct-render cancellation control with temporary destinations and picker substitution.
- **343. Live editing.** Checked [Clip repeats](specs/desktop-workbench/evidence.md#phase-343-clip-repeat-frames) and [Send edits](specs/csd-generation/evidence.md#phase-343-mixed-send-frames) at their audio frames. Extended [manual gain placement](specs/host-execution/evidence.md#phase-343-installed-manual-gain-placement) with held audio, stale rejection, Undo and Master last. Keep independent Score warming deferred until the output device can stay ready without repeating project initialization.
- **344. Desktop interaction.** [Paired save views](specs/desktop-workbench/evidence.md#phase-344-competing-save-comparison), [named dialog headings](specs/desktop-workbench/evidence.md#phase-344-dialog-headings) and [Output copying during playback](specs/desktop-workbench/evidence.md#phase-344-output-during-playback) are covered. Finish the 26-panel command and focus audit, outer dialog names, typography, editor context menus, zoom, wheel gestures and remaining matched captures. Separate simulated input from actual keyboards, pointing devices and displays.
- **345. Long sessions.** [Forty-six silent starts](specs/rust-development/evidence.md#phase-345-stop-and-replay-diagnostics) checked Stop and replay on the edited study. Measure installed startup, large saves, edit latency, retained memory, replay and cancellation under controlled conditions. Keep timing opt-in.
- **346. Build entry points.** [An optional launcher](specs/rust-development/evidence.md#phase-346-offline-native-launcher) passed a standalone export on Apple silicon. Keep reference, WASM, documentation and release tooling until equivalent paths pass.
- **347. Candidate reassessment.** [Continue testing](specs/rust-development/migration-readiness.md#phase-347-candidate-assessment). Repeated local rollback, SQLite exchange and recovery. The [hosted desktop, installer and audio checks](specs/rust-development/evidence.md#phase-347-hosted-verification) passed after the move. Qualify installed recovery, Rust client rejection, physical audio and MIDI on one candidate. Release promotion and archival require their own decisions.

## Remaining automation

The [expanded Windows checks](specs/rust-development/evidence.md#hosted-verification-of-794ec0057) passed on `794ec0057`. Repeat the [matched visual comparisons](../apps/blue/audit/README.md) for remaining workflow states and add missing capture fixtures. The deployed [recovery listener](specs/rust-development/evidence.md#default-branch-runner-recovery) reported both integration runs. Keep physical and installed checks in the [platform assessment](specs/rust-development/migration-readiness.md#phase-395-candidate-assessment).

### Phases 348–358 and remaining checks

Completed the automated checks in order 353, 350, 351, 354, 355, 356, 352 and 348. See [release checks](changes/archive/2026-12-29-automate-desktop-release-checks/tasks.md) and the individual workstreams below.

The Windows portable and desktop launchers passed on `522dcd196`. Linux packaged rollback preserved settings, library journals and referenced media on isolated profiles. Repeat with system installations. Use the [optimized Score comparison](specs/desktop-workbench/evidence.md#phase-358b-dense-score-controls) as a baseline for installed presentation checks. Keep physical checks separate.

- **349. Editor menus.** [Compared Linux Live Code menus](specs/desktop-workbench/evidence.md#phase-349-live-code-menus) at both sizes and densities. Keep native macOS and Windows comparisons separate.
- **350. Panel commands.** [26 panel commands](specs/desktop-workbench/visual-audit.md#phase-350-window-commands) passed hidden and closed tests. Added [populated dispatch and traversal](specs/desktop-workbench/visual-audit.md#phase-350-populated-navigation). Continue [native checks](changes/audit-populated-panel-commands/tasks.md).
- **351. Dialogs and transient controls.** [Permission and offline actions](specs/desktop-workbench/evidence.md#phase-351-constrained-dialogs) passed. Added [managed overlay checks](specs/desktop-workbench/evidence.md#phase-351-managed-overlays). Continue [title, clipping, transient and native checks](changes/unify-dialog-and-transient-typography/tasks.md).
- **352. Installed recovery and rollback.** [Linux packaged recovery, rollback and cancellation](specs/desktop-workbench/evidence.md#phase-352-packaged-linux-recovery) passed on a disposable project. Added [packaged crash, media and WAL checks](specs/desktop-workbench/evidence.md#phase-352-automated-package-rollback). Repeat the [paired render study](changes/compare-exchanged-composition-audio/tasks.md) and extend [packaged settings and journal rollback](specs/desktop-workbench/evidence.md#phase-358c-packaged-linux-library-rollback) to system installations.
- **348. Windows storage.** The [publication test](specs/rust-development/platforms.md#phase-348-wav-publication-on-disposable-storage) passed on APFS, Linux and a disposable Windows exFAT image after correcting export identity and rollback. Physical removable drives remain open.
- **353. Offline launcher.** [Linux frozen commands](specs/rust-development/evidence.md#phase-353-frozen-launcher-on-linux) passed. The [Windows desktop trial](specs/rust-development/evidence.md#phase-353-windows-launcher-verification) also passed. The [portable check and rebuild diagnostic](specs/rust-development/evidence.md#phase-358d-windows-portable-check-and-desktop-rebuild-diagnostic) confirmed the offline graph and a RUSTC environment change. The [aligned compiler](specs/rust-development/evidence.md#phase-353-windows-compiler-alignment) cut the Windows repeat build from 4 min 26 s to 0.72 s.
- **354. Audio lifecycle.** [Linux Stop and replay](specs/rust-development/evidence.md#phase-354-linux-stop-and-replay) passed with paced null output. Added [macOS simulated startup, cancellation and retry](specs/rust-development/evidence.md#phase-354-desktop-render-and-startup). Continue [controlled lifecycle measurements](changes/measure-desktop-audio-lifecycle/tasks.md).
- **355. Composition workloads.** [Linux diagnostics](specs/rust-development/evidence.md#phase-355-linux-composition-diagnostics) cover six headless probes. Measured [packaged Linux sessions](specs/rust-development/evidence.md#phase-355-fresh-packaged-linux-sessions). Profile the post-edit delay shared by Save and Undo, then compare presented frames and memory against a warmed control.
- **356. Real projects.** [Two Linux desktop and exchange cases](specs/desktop-workbench/evidence.md#phase-356-linux-project-exchange) passed. Two [additional Score cases](specs/desktop-workbench/evidence.md#phase-356-score-examples) passed. Qualify compact tempo syntax against transport, clock and generation before accepting Tracker. Continue case-by-case review of the [remaining projects](specs/rust-development/bundled-project-compatibility.md).
- **357. Release readiness.** [Continue tester builds](specs/rust-development/migration-readiness.md#phase-357-candidate-assessment). Reassess promotion after the remaining checks pass on a single candidate.
- **358. Automated follow-ups.** [Constrained prompts](specs/desktop-workbench/evidence.md#phase-358a-discard-and-fallback-prompt-checks) and [dense Score controls](specs/desktop-workbench/evidence.md#phase-358b-dense-score-controls) passed simulated checks. The [optimized Linux and Windows comparisons](specs/rust-development/evidence.md#phase-358e-optimized-score-comparison) improved dense range editing and history in both run orders. The [Windows panel order study](specs/rust-development/evidence.md#phase-358g-windows-generated-csd-isolation) did not reproduce the Generated CSD slowdown. Check scroll and menu behavior on physical displays.

### Phase 359 — JavaScript and Python syntax highlighting

[Implemented and checked](specs/desktop-workbench/evidence.md#phase-359-script-highlighting) for declared JavaScript and Python source. The same grammars work without execution permission. Console input stays plain to preserve history and multiline submission.

### Phase 360 — Note Processors in Score Object Properties

[Implemented](specs/desktop-workbench/evidence.md#phase-360-placement-note-processors) the placement chain in Score Object Properties. The inline toolbar contains ▲ ▼ + −. Right-click the list or press Shift+F10 for clipboard and preset commands. Existing dialogs retain Save and Cancel.

### Phase 361 — Sound layer group headers and spacing

[Implemented](specs/desktop-workbench/evidence.md#phase-361-sound-group-headings) compact named Sound groups. Double-click a heading to rename that group in Score Manager. The group N sits beside the name. The shorter, dark spacer shows only + on hover.

### Phase 362 — Independent resizing for minimized panel previews

[Implemented and tested](specs/desktop-workbench/evidence.md#phase-362-independent-preview-sizes) independent preview resizing and per-panel, per-edge layout memory. Pinning uses the dock size. Reopening a preview restores its own size, clamped to available space.

### Phase 363 — Select and copy Output text

[Implemented](specs/desktop-workbench/evidence.md#phase-363-output-selection) pointer and word selection across Output text surfaces, focused Copy, rolling log retention and preview menu handling.

### Phase 364 — Share layout persistence machinery

[Shared bounded reads and coalesced publication](specs/rust-development/evidence.md#phase-364-layout-persistence) across panel and window layouts. Each owner retains its worker, revisions, warnings and quit hook. Zoom and Recents remain independent.

### Phase 365 — Consolidate dynamic Mixer contracts

[Consolidated all eight desktop predictions](specs/rust-development/evidence.md#phase-365-dynamic-mixer-contracts) and checked routing limits at the model and host boundary. The host continues to enforce negotiated capacity and own confirmed receipts.

### Phase 366 — Separate launcher responsibilities

[Separated launcher responsibilities](specs/rust-development/evidence.md#phase-366-launcher-responsibilities) while retaining one session owner and the existing refresh coordination.

### Phase 367 — Organize substantial test suites

[Extracted six suites](specs/rust-development/evidence.md#phase-367-desktop-and-host-test-suites) with unchanged test identities, ignored cases, fixtures and file dialog coverage.

### Phase 368 — Give the engine session a cross-platform name

[Renamed the shared engine worker](specs/rust-development/evidence.md#phase-368-crossplatform-engine-session) and isolated platform process helpers. Windows CI still requires the three staged-recording cleanup results.

### Phase 369 — Simplify Workbench ownership

[Grouped audio lookup cancellation](specs/rust-development/evidence.md#phase-369-workbench-audio-lookup-ownership) and preserved the original project grant through reference selection and copy staging. Late replies cannot retire a replacement.

### Phase 370 — Disposable GPUI-free crate experiment

[Measured a GPUI-free history and meter library](specs/rust-development/evidence.md#phase-370-disposable-desktop-session-crate-trial) in a disposable export. Keep the desktop package intact. The isolated tests ran faster, but the app still needed to relink and the combined test binaries grew.

### Phase 371 — Compact Csound tempo statements

[Tracker playback and disk audio](specs/desktop-workbench/evidence.md#phase-371-tracker-playback) passed after aligning ordinary [compact Score tempo](specs/csd-generation/evidence.md#phase-371-compact-score-tempo) with engine automation and transport.

### Phase 372 — First edit latency

[Reproduced the delay](specs/rust-development/evidence.md#phase-372-first-edit-latency) between the first dirty title and immediate Undo on Linux. Reusing the Mesa shader cache reduced median Add Marker through Save from 1.20 s to 96 ms. Native graphics remain separate.

### Phase 373 — Real project exchange

[Four reviewed exchanges](specs/csd-generation/evidence.md#phase-373-instrument-edit-exchange) passed with native Rust, Node and Chromium WASM. New LineObject2 and PianoRoll edits passed measured offline comparisons.

### Phase 374 — Rendered desktop checks

[Populated audio repair and ruler forms](specs/desktop-workbench/evidence.md#phase-374-populated-dialogs) passed constrained typography, accessibility tree and cancellation checks.

### Phase 375 — Installed recovery and rollback

[Verified replacement and downgrade](specs/rust-development/evidence.md#phase-375-installed-linux-rollback) under a private dpkg root. Recovery, WAL restore and three launches with one automatic legacy migration passed.

### Phase 376 — Sustained workloads

[Repeated desktop playback, cancellation and disk renders](specs/rust-development/evidence.md#phase-376-sustained-desktop-workloads) passed. Three installed Linux sessions passed 60 edit cycles and 117 saves. RSS rose 20 KiB between first and last marked save in each.

### Phase 377 — Guard editor drafts

Changed editor drafts survive backdrop clicks and require an explicit discard decision. [Evidence](specs/desktop-workbench/evidence.md#phase-377-guard-editor-drafts).

### Phase 378 — Align Project Properties fields

Long notes and advanced options wrap from the top. Title and Author share field geometry. [Evidence](specs/desktop-workbench/evidence.md#phase-378-align-project-properties-fields).

### Phase 379 — Safe confirmation choices

Save and Apply use shared decision roles. Revert starts on Cancel. [Evidence](specs/desktop-workbench/evidence.md#phase-379-safe-confirmation-choices).

### Phase 380 — Restore control contrast and zoom

Themed controls retain their outlines during interaction. Score and Blue Live chrome scale with zoom. [Evidence](specs/desktop-workbench/evidence.md#phase-380-restore-control-contrast-and-zoom).

### Phase 381 — Keyboard access to colors and lines

Keyboard users can choose named color presets and navigate line rows without losing the active input. [Evidence](specs/desktop-workbench/evidence.md#phase-381-keyboard-access-to-colors-and-lines).

### Phase 382 — Shared dialog presentation

Shared modal frames use a common inset, edge, radius and predictable opening. Primary and destructive choices remain visually distinct. [Evidence](specs/desktop-workbench/evidence.md#phase-382-shared-dialog-presentation).

### Phase 383 — Consistent action icons

Compact toolbars use shared drawn icons and retain accessible action names. [Evidence](specs/desktop-workbench/evidence.md#phase-383-consistent-action-icons).

### Phase 384 — Panel layout corrections

Console commands, MIDI selectors and repeat units align. Unsized bottom Mixer previews open taller. [Evidence](specs/desktop-workbench/evidence.md#phase-384-panel-layout-corrections).

### Phase 385 — Desktop wording

Desktop labels use readable values, singular counts and consistent menu punctuation. Console headers follow the selected language. [Evidence](specs/desktop-workbench/evidence.md#phase-385-desktop-wording).

### Phase 386 — Layout recovery diagnostics

Blue reports layout recovery and protects unreadable preferences until an explicit Reset Windows. [Evidence](specs/desktop-workbench/evidence.md#phase-386-layout-recovery-diagnostics).

### Phase 387 — Apple silicon CI reliability

Share the GPUI runner with host MIDI checks, retry only confirmed runner acquisition failures and compare queue time with runner consumption. Preserve every covered installer build. Keep all Mac coverage on Apple silicon. [Baseline and rollout](specs/rust-development/evidence.md#phase-387-apple-silicon-ci-reliability).

### Phase 388 — Reproducible visual acceptance

Pair populated GPUI and historical Electron fixtures for the recent desktop corrections at normal and constrained sizes. Record revision, zoom, scale, content and deliberate differences. Separate simulated layout results from native screenshots.

[Results](specs/rust-development/evidence.md#phase-388-matched-visual-acceptance) include six reproducible studies and three inspected form comparisons.

### Phase 389 — Dialog typography and accessibility

Finish the [dialog and transient checks](changes/unify-dialog-and-transient-typography/tasks.md) across forms, prompts, tooltips, notifications and completion lists. Verify accessible Kit titles, clipping, focus and safe keyboard choices against the 26-panel audit and Phases 377–386. Track physical input and screen readers separately.

[Automated results](specs/desktop-workbench/evidence.md#phase-389-accessible-modal-names-and-transient-checks) cover named dialogs and transient controls. Keep native checks and unavailable text-run measurements open.

### Phase 390 — Real project exchange and audio

Extend the [bundled inventory](specs/project-xml/evidence.md#bundled-project-inventory) on disposable copies. Exercise bidirectional edits, saves, reopening, nested references, media, generation and measured audio. Retain per-project grants and separate external execution, unrun cases, rejections and failures.

[Return edits and audio](specs/csd-generation/evidence.md#phase-390-real-project-return-edits) distinguish portable generation, reviewed playback and excluded runtime paths.

### Phase 391 — End-to-end composition

Extend [cumulative desktop acceptance](electron-parity.md#cumulative-desktop-acceptance) from Welcome and New Project through instruments, Score, nested objects, timing edits, history, clean-state restoration, save, reopen, playback, replay, rendering and safe cancellation. Identify typed setup and substituted pickers at each boundary.

[Cumulative checks](specs/desktop-workbench/evidence.md#phase-391-composition-after-cancellation) separate simulated controls and picker responses from typed model exchange and measured PCM.

### Phase 392 — Installed performance and memory

Keep timing opt-in and retain raw samples. Measure cold and warm startup, open and save, dense Score, Piano Roll, nested BSB edits, retained history, close and shutdown. Track compile, first verified audio, Stop, replay, render throughput and cancellation cleanup. Separate native presentation, null audio and hardware.

[Raw observations](specs/rust-development/evidence.md#phase-392-installed-and-simulated-workload-results) cover 23 installed Linux sessions plus Apple silicon test application measurements. Native display, release editor and device results remain open.

### Phase 393 — Upgrade, recovery and rollback

Extend disposable Linux qualification across supported systems. Exercise settings, library journals, legacy migration, referenced media, interrupted saves and renders, downgrade and reopen. Protect existing installations and profiles.

[Upgrade and recovery](specs/rust-development/evidence.md#phase-393-candidate-downgrade-and-recovery) passed on isolated Linux packages and shared library components. Whole-system and live-write interruption checks remain open.

### Phase 394 — Platform and engine qualification

Check the installed Windows launcher, engine transport and desktop client. Record audio, MIDI, storage, input and Apple silicon CI recovery results. Identify outstanding hardware, display, isolated account and default-branch requirements.

[Verified candidate jobs](specs/rust-development/evidence.md#phase-394-candidate-platform-and-runner-checks) include Apple silicon watcher recovery and installed Windows host transport. The [installed Windows follow-up](specs/rust-development/evidence.md#hosted-verification-of-794ec0057) passed. Confirm the recovery listener after default-branch deployment.

### Phase 395 — Release-readiness reassessment

Assess one recorded installed candidate across platforms. Reconcile the parity inventory, capability evidence, migration-readiness report and active changes. Archive only verified work and separate release blockers from enhancements. Preserve independent decisions on release promotion, tagged workflows and Electron archival.

[Candidate decision](specs/rust-development/migration-readiness.md#phase-395-candidate-assessment) — Continue tester builds. Keep promotion, tagged workflow changes and Electron archival separate. [Reconciliation](specs/rust-development/evidence.md#phase-395-installed-candidate-reassessment) leaves 19 active changes with 38 unchecked tasks.

### Phase 396 — Score and Blue Live control boundaries

[Four matched comparisons](specs/desktop-workbench/evidence.md#phase-396-control-boundaries) verified the Score and Blue Live outlines at 100% and 120% zoom. Native 2× inspection remains separate.

### Phase 397 — Populated Window command routing

[All 26 shared panels](specs/desktop-workbench/visual-audit.md#phase-397-window-command-routing) passed simulated routing from text and Score on Apple silicon. The [next hosted run](https://github.com/kunstmusik/blue/actions/runs/52814826416) passed the Control bindings on Windows and Linux. Extend the [panel audit](changes/audit-populated-panel-commands/tasks.md) to remaining populated layouts, native focus and assistive technology.

### Phase 398 — Dialog, focus and panel comparisons

[Compared 31 pairs](specs/desktop-workbench/evidence.md#phase-398-matched-desktop-controls) at normal and constrained sizes. Repeat with native 2× hardware, system prompts and assistive technology.

### Phase 399 — Installed Linux zoom persistence

[All 100 restarts](specs/desktop-workbench/evidence.md#phase-399-installed-linux-zoom-persistence) restored the expected zoom and marker geometry. Measure physical and multi-window presentation separately.

### Phase 400 — Desktop playback and render cancellation

[Measured Play, replay and cancellation](specs/rust-development/evidence.md#phase-400-desktop-playback-and-render-cancellation) with a packaged engine. Keep the 64-frame timing gap and physical output open.

### Phase 401 — Installed profile downgrade and restore

[Four Apple silicon launches](specs/rust-development/evidence.md#phase-401-installed-profile-downgrade-and-restore) passed migration, journal recovery and rollback. Run the same probe with two installed Windows payloads in a disposable graphical session.

### Phase 402 — Populated panel focus and history

[Populated Window checks](specs/desktop-workbench/evidence.md#phase-402-populated-panel-focus-and-history) exposed and fixed missing named focus destinations in Clips and Blue Live. Keep native traversal and screen-reader checks open.

### Phase 403 — Render cancellation at smaller blocks

[64-frame cancellation study](specs/rust-development/evidence.md#phase-403-render-cancellation-at-smaller-blocks) retained all five missed windows in the original fixture. Both workloads passed destination protection, cleanup and retry checks.

### Phase 404 — Permission and MIDI import comparisons

[Permission and MIDI comparisons](specs/desktop-workbench/evidence.md#phase-404-permission-and-midi-import-comparisons) cover the two offscreen widths. Keep native prompts and platform input checks separate.

### Phase 405 — Keep keyboard focus in decision prompts

[Linux X11 checks](specs/desktop-workbench/evidence.md#phase-405-linux-decision-prompts-and-output) exposed a focus escape and verified the fix in the unmodified Debian payload. Keep physical input and native prompts separate.

### Phase 406 — Wake offline renders on Cancel

[Worker wake and progress delivery](specs/rust-development/evidence.md#phase-406-offline-render-cancellation-timing) passed all three 64-frame series on Apple silicon. Keep installed desktop and cross-platform measurements separate.

### Desktop integration sequence

The side review used 396–400 before phases 396–406 landed. The following entries preserve both the earlier results and the requested integration order. [Integration evidence](specs/rust-development/evidence.md#phase-407-desktop-integration-candidate) is separate from Phase 395 release readiness.

### Phase 407 — Qualify the branch (integration 396)

Verify the base, candidate SHA, hosted checks, four tester downloads, stock Csound, Windows smoke tests and installed transport. Record failures and recovery separately.

### Phase 408 — Prepare the workflow transition (integration 397)

Carry the disposable exFAT test onto trusted develop pushes. Retain the existing branch, PR and installer coverage. The [updated branch push](specs/rust-development/evidence.md#phase-409-integration-handoff) passed, including the guarded virtual disk check.

### Phase 409 — Draft integration PR (integration 398)

[Draft PR 825](https://github.com/kunstmusik/blue/pull/825) was held for owner review. The owner subsequently approved integration and beta publication in Phases 410–416.

### Phase 410 — Integrate the Rust desktop

The owner approved the regular merge of [PR 825](https://github.com/kunstmusik/blue/pull/825). [Develop checks and all four installers](specs/rust-development/evidence.md#phase-410--rust-integration-on-develop) passed. Temporary branch rules were retired. The [Mac listener](specs/rust-development/evidence.md#default-branch-runner-recovery) reported both develop runs.

### Phase 411 — Package Blue 3.0.0-beta.8

[Distinct beta and test installers](specs/rust-development/evidence.md#phase-411--beta-package-identity) use the desktop Cargo version and include reviewed notices.

### Phase 412 — Transition tagged beta releases

[Tagged beta delivery](specs/rust-development/evidence.md#phase-412--tagged-beta-delivery) now uses Rust packages with read-only rehearsal, annotated tags, a manifest and checksums. The npm channel stays separate.

### Phase 413 — Upgrade and rollback

[Disposable downgrade and restore](specs/rust-development/evidence.md#phase-413--disposable-downgrade-and-restore) demonstrated a beta.7 incompatibility with newer AudioClip timing data. Preserve the original projects and profile.

### Phase 414 — Desktop acceptance

[Candidate verification](specs/rust-development/evidence.md#phase-414--candidate-qualification-tooling) ran on the rehearsed and published files. Physical hardware and accessibility checks remain separate.

### Phase 415 — Tester documentation

The [installation guide](../docs/beta-installation.md) records platform requirements, known limitations and rollback alongside the [beta changelog](../CHANGELOG.md).

### Phase 416 — Publish beta.8

[Blue 3.0.0-beta.8](https://github.com/kunstmusik/blue/releases/tag/v3.0.0-beta.8) shipped from `33b212348`. See [release evidence](specs/rust-development/evidence.md#phase-416--beta8-publication) and the [beta decision](specs/rust-development/migration-readiness.md#phase-416-beta-decision). Stable promotion and Electron archival remain separate decisions.

### Beta.9 stabilization

These phases qualify the desktop on develop. Publication, signing, stable migration and retirement of the historical reference require separate decisions.

### Phase 417 — Offline render cancellation

[Linux cancellation](specs/rust-development/evidence.md#phase-417-windows-progress-and-linux-cancellation) protected the competing file and verified retry audio in all 230 attempts. The original click missed 19/20 measured debug windows and 2/20 with optimized application code. The [Windows reader tests passed](specs/rust-development/evidence.md#phase-417-hosted-windows-results). The original series missed all 20 measured windows during simulated dispatch. All 20 prelocated clicks succeeded. Keep matched-progress qualification open.

### Phase 418 — Windows upgrade and rollback

The [installer rehearsal](specs/rust-development/evidence.md#phase-418-windows-installer-rehearsal) checks verified installers, settings, Libraries journal replay, media and independent backup restore. All four hosted Windows launches passed on the public beta and the Develop build at `f0a48a4cf`. All four used abrupt termination.

### Phase 419 — Windows engine transport

[Concurrent owners](specs/rust-development/platforms.md#phase-419-concurrent-engine-owners) maintained independent playback, meters and Stop behavior on Apple silicon. All three named cases and process cleanup passed with the installed Windows engine and DLL. Keep physical drivers and device loss separate.

### Phase 420 — Real projects and measured sound

[Return edit audio](specs/csd-generation/evidence.md#phase-420-return-edit-audio) matched the reference in all edited stages of four digest-checked compositions. The 40 offline renders include the four originals. No expansion of script or External grants.

### Phase 421 — Populated panels, keyboard and zoom

[Populated shortcuts and repair](specs/desktop-workbench/visual-audit.md#phase-421-zoomed-shortcuts-and-repair) passed with simulated focus traversal, editor values and nested discard decisions through zoom and resize. Keep native input, speech and display checks open.

### Phase 422 — Installed performance and memory

[All 23 isolated launches](specs/rust-development/evidence.md#phase-422-installed-beta-workload) of the public Linux beta completed. Marker through the next command took about 1.15 s with an empty Mesa cache and 0.10 s on reuse. Repeat on native graphics before attributing the delay.

### Phase 423 — User guidance and qualification review

The [manual](../docs/manual/README.md) covers Rust setup, the first project, audio, MIDI and rendering. The [stabilization review](specs/rust-development/migration-readiness.md#phase-423-stabilization-review) lists remaining Windows, platform and performance checks. Keep the Apple silicon acquisition issue separate from installer execution. No release changes.

### Phase 424 — Simulated Cancel dispatch

[The Cancel study](specs/rust-development/evidence.md#phase-424-simulated-cancel-dispatch) isolated the cost of completing a GPUI update between the two simulated events. With live lookup and no explicit waits, combining the events reduced median request time on Apple silicon from 3991 to 66 µs. Single-update delivery caught all measured windows on [Linux and Windows](specs/rust-development/evidence.md#linux-and-windows-dispatch-results). Both original timing controls failed. All retry checks passed. Keep installed input qualification separate.

### Phase 425 — Installed first edit

[Twenty launches](specs/rust-development/evidence.md#installed-linux-measurements) separated the first title from Score and marker frames on the published Linux beta. An empty Mesa cache delayed the first marker even after the Score appeared. Waiting to accept input increased median launch-to-marker time. Repeat with native graphics under the [installed composition plan](changes/measure-desktop-composition-workloads/tasks.md).

### Phase 426 — Confirmed audio changes

Show audio actions and differences only for content the active engine has confirmed. Keep unsaved project state independent and verify late replies and history in [ordinary project editing](specs/desktop-workbench/evidence.md#focused-undo-after-idle-settlement).

### Phase 427 — Project editing across views

Group typing into project history and keep Score Object Properties editable. Settle ordinary text before switching targets, saving or starting a performance. Protect incomplete input and stale targets.

### Phase 428 — Inline editing and commands

Use the same editing rules for inline SoundObject and Blue Live fields. Remove ordinary draft decisions and retain explicit modal, library and live audio actions.

### Platform checks

The [physical MIDI track](specs/rust-development/platforms.md#physical-midi-input) runs separately. Test the new application-wide midir service in installed Apple silicon, Linux and Windows builds. Check held keys, device loss, Rescan, rapid replacement and driver overruns with real hardware.

### Verification notes

- **Render safety.** The [direct output control](changes/compare-exchanged-composition-audio/tasks.md) passed with disposable profiles. Keep the isolated account and paired progress views open.
- **Windows storage.** Repeat the virtual exFAT publication and competition checks on a physical removable drive. Track Electron’s hard-link refusal separately. See [file identity checks](specs/rust-development/platforms.md#file-identity-checks-to-qualify-on-windows).
- **Editing during playback.** [Paired Clips views](specs/desktop-workbench/evidence.md#playing-clip-after-an-edit) cover a simulated half-cycle before and after an edit. [Both mixed Send assignments](specs/csd-generation/evidence.md#phase-334-reopen-a-mixed-send-pair) have desktop Undo and settled stereo checks. [Exact Send frames](specs/csd-generation/evidence.md#phase-343-mixed-send-frames) and [three Clip repeats](specs/desktop-workbench/evidence.md#phase-343-clip-repeat-frames) passed on Apple silicon with paced null output.
- **Measurements.** Collect [manual Rust diagnostics](specs/rust-development/evidence.md#manual-rust-desktop-diagnostics) on all three targets when requested. Keep controlled installed comparisons separate.
- **Presentation.** The [constrained MIDI and completion checks](specs/desktop-workbench/evidence.md#narrow-midi-templates-and-opcode-categories) cover the default template and oscillator suggestions. Repeat at other display scales. Keep the existing visual checks separate from real keyboard, device and display qualification.
- **Build entry points.** Keep both Cargo projects independent. Keep the [native launcher](../rust/README.md#offline-native-launcher) optional while resolving the desktop rebuild cost. Preserve comparison fixtures, documentation builds, CLI, release checks and packaging until each has a tested replacement.
