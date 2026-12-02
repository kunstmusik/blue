# Machine Editor, Resource and History Contract

## Authoring surface

Creation menus present Machine as the unified object type. Legacy loader aliases and deprecated public constructors remain accepted but are not separate creation choices. Displayed object names, including imported names containing Sound or ObjectBuilder, remain authored content.

Machine uses one editor whose visible tabs follow output mode: Audio shows Interface, Instrument, Automation, UDO and Comments; Score shows Interface, Score and Comments; Both shows all six. Interface remains available for literal control substitution in every mode. When a selected tab becomes hidden, show Interface and restore the previous tab when it becomes available unless the user explicitly selects another tab. Hidden tabs retain all authored content and show no inactive-content banners. Automation is performance-time private-instrument automation. Generator-only controls continue to substitute literal values. Comments at Machine level remain distinct from the embedded instrument metadata.

The gear beside Test opens Machine Configuration in the editor’s host window. The dialog presents an accessible Audio / Score / Both segmented selector with descriptions for each mode. Selecting a mode updates only the dialog draft. Apply submits one output edit, and Cancel, Escape, or dismissal discards the draft. Retargeting the editor or changing the committed output discards any open draft. The Score tab retains its independent CSOUND_SCORE / SCRIPT source selection. Audio is the default and requires no script: it plays one automatic embedded-instrument note. Score runs the custom generator with the embedded synthesis path inactive. Both runs the generator with self and ordinary note destinations available; it adds no automatic note. Explain that Score can produce audible results through other instruments.

SCRIPT exposes the existing four languages, external command controls and runtime indicators. In Audio, hide the Score tab and hide or disable Machine-local processor/time-behavior controls. In Score, hide Instrument, Automation and UDO tabs. Selecting a source or editing retained code never silently changes output. Output and source edits retain all programs, note text, commands, private code and presets. Validate output transitions, timing defaults, reserved-name rules and dependent placements atomically. Reuse clip mute rather than adding a fourth inactive output choice.

Reuse existing BSB interface, preset, instrument/code, opcode and normalized curve views. Preserve authored BSB typography. App chrome uses existing semantic typography roles, shared UI controls and popout-hosted portals. Editor tab selection and expanded/collapsed panels remain renderer session state.

The Score toolbar has an info icon beside Score source that opens contextual help rather than persistent guidance text. Score-mode help explains ordinary numeric/named targets with examples; Both-mode help also explains `<MACHINE_ID>`, mixed destinations and the absence of an automatic note. Help uses a host-document portal, modal focus handling, Close/backdrop/Escape dismissal and popup event isolation in docked and floated editors. Help or insertion affordances must not rewrite ordinary authored targets implicitly.

The existing shared Edit code checkbox appears inside Score, Instrument and UDO tab toolbars, never in the top-level header or non-code tabs. These controls edit the same authoring-permission setting through the existing typed history patch; they do not change the separate interface layout lock. Locked code and UDO content remain available for inspection and copying. Only External scripts show the command line. Comment and command line edits use the existing text history grouping. Score editors offer BSB replacement completions and include the self target in Both mode. Help visibility and tab fallback do not create project edits.

The Test action generates score for inspection. Audition timeline Machines and Instance placements from the score selection. Keep Audition in the library draft editor so users can hear unsaved changes.

Score object Test failures and failed editor actions surface in a dismissible error dialog in the originating editor's host window. The dialog keeps the diagnostic available for copying and restores focus to the initiating control when it remains available. Playback failures report a toast from the playback store. Python score evaluation allows 30 seconds by default and reports the operation and limit on timeout. External command failures propagate through score generation for both Machine and legacy External objects. Testing an individual object can generate score even if its timeline layer is muted. Normal playback honors the layer mute.

## Typed document seam

Add a Machine-specific snapshot variant to the existing score-object document union. It carries the existing target identity/revision, outputMode, retained scoreMode and language, retained source fields, shared BSB snapshot, local parameter projections, comments and derived active-path capabilities. Output is the sole persisted activation state; capabilities do not create duplicate authored flags. Snapshot data is serializable and has no model or runtime object references.

Add a discriminated Machine patch union under the existing updateTypeSpecificEditor/document route. Supported intents include setting outputMode, independently changing score-source configuration, editing script/note text/commands, editing private instrument sections, applying existing BSB interface/preset operations, changing a local curve and editing comments. Existing generic patch paths must not bypass final-state or Live-reference validation.

Represent each source edit with an explicit field. A patch cannot silently reinterpret generic text as score or orchestra based on whichever tab is open. Validate full proposed state before mutation. Output changes that need a legal timing default are one history transaction and preserve the previous state for undo. Snapshots/history and canonical serialization use authored timing, independently of effective legacy Sound getters, so inactive repeat settings survive save/reload.

Production identity/snapshot/reducer/runtime/resource dispatch recognizes Machine and its active capabilities. Legacy method adapters delegate to canonical storage. Update test-preview syntax and execution selection, score conversion actions, palette/type labels, resource classification and capability lists, typed clipboard payload handling, and editor popout restoration.

## Ownership and history

Main-process BlueData and the established document bridge own project mutations. Reuse ProjectHistory preparation, typed patches and approved structural adapters. No renderer model writes or new history owner are allowed.

| Edit                        | Example semantic label                          | Required restoration                                                                                                           |
| --------------------------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Creation/insertion          | Add Machine                                     | Content, placement, target identity, dirty state and references                                                                |
| Output selection            | Change Machine output                           | AUDIO/SCORE/BOTH, legal timing defaults, inactive source/template content, dependent placement validation and runtime bindings |
| Custom score configuration  | Change Machine score source                     | Source kind/language, unchanged output, inactive source content and capabilities                                               |
| Code/note text/command      | Edit Machine score / Edit Machine instrument    | Exact source whitespace, values, names and identity                                                                            |
| Interface/layout/preset     | Existing BSB semantic labels applied to Machine | Widget/preset/parameter IDs, locks, internal references and values                                                             |
| Curves                      | Edit Machine automation                         | Parameter ID, exact resolution, points, automation state and running reconciliation                                            |
| Shared resource replacement | Replace Machine definition                      | One shared library target, all Instances, order and dirty state                                                                |

Every modified edit class needs commit→undo→redo tests. Check canonical XML, stable identities and links, dirty state, history labels, published snapshots and required running-engine reconciliation. Cancelling previews restores committed canonical/runtime state. Undoing a local edit does not require a live engine to be available.

## Runtime reconciliation

Reuse existing stopped/playing and structural-recompile policies. Target/language/source/output changes invalidate disposable compiled bindings and use the existing structural reconciliation route. Value changes supported by existing parameter channels use their established update route. No promise is made to live-compile an arbitrary new private instrument in place.

A rejected edit changes no project state, history cursor, live bindings or library data. A host compilation failure retains authored changes already committed through history and reports the failure separately, preserving normal retry/recovery behavior.

## Libraries, preview, freeze and Live

The Automation pane owns its parameter-selection dialog and draft toggles. The dialog lives in the pane’s hosting document. Confirming applies the selected changes through typed history patches. Dismissal, Escape, and pane closure discard the draft, and closing returns focus to the opener while it remains mounted.

Project and unified-library editors operate on the same canonical Machine schema. Local standalone saves emit canonical Machine resources. BlueShare targets Blue 3 and accepts canonical Machine resources. Supported legacy BlueShare downloads continue through the shared reader. Exports to destinations that require Java-compatible resources reject canonical Machine XML explicitly.

Freeze renders a disposable project and saves a copied original Machine inside FrozenSoundObject. Restore and reopen use the canonical resource reader and repair existing reference identities through the normal bridge. Preview shares the normal host preparation and errors and cannot update the active model with temporary resource bindings.

SCORE-only Live eligibility is checked through all insertion and mutation paths. Changing a library Machine already referenced from Live Space to AUDIO or BOTH is rejected before the edit commits. The user receives the incompatible placement reason and can move/remove the Live references before changing output. Retained inactive instrument content in SCORE remains allowed. Keep the current Live editor selection while clipboard XML hydrates or a library transfer awaits confirmation. Clear it only when the published document no longer contains the selected Live object. Rejected and stale operations keep the previous selection.

## Required UI and bridge validation

Verify new Audio creation and audition without script entry, all three output choices independently of custom source/language, retained hidden content, mode-dependent tabs and safe tab fallback, contextual help in docked/popout documents, local placement of the shared code lock, no inactive-path execution or extra automatic note in Both, mixed-target help, one shared interface across Score/Instrument views, imported comment/lock distinctions, code syntax and runtime status, local curves, preset identity, keyboard test action, popouts, clipboard/library insertion, preview cancellation and freeze/restore. UI snapshots and histories must expose Machine while preserving imported object names.


## Playback integration with develop (2026-11-10)

The renderer playback store remains the sole owner of playback lifecycle state. Library draft auditions attach their editor token and draft session to the current playback attempt. Starting/playing/stopping phases carry that captured ownership; `auditionOwner` and `auditionLibrarySessionId` are atomic compatibility projections, not separate authored or lifecycle state. Existing attempt IDs, session watermarks and clock acceptance remain authoritative.

| Current phase | Event | Next phase and ownership behavior |
| --- | --- | --- |
| Available for start | Library draft audition | Starting captures editor owner and draft session before awaiting patch settlement or IPC. |
| Starting/playing | Engine status or matching start completion | Preserve the attempt's ownership; an ordinary-playback mode report clears its audition projection. |
| Starting/playing | Another editor closes | Ignore a stop request with a different owner token. |
| Starting/playing | Owning editor closes or cancels | Request stop, revoke starting authority and clear projected audition ownership immediately; main owns temporary playback-resource disposal. |
| Stopping/terminal/replaced | Late start success or failure | Ignore stale completion. An explicitly cancelled audition failure does not replace stopping state with an error. |
| Any phase allowing restart | Ordinary playback start | Allocate a new attempt with no audition ownership. |
| Active | Terminal status, error or reset | Clear ownership together with the lifecycle projection and existing clock cleanup. |

Deferred-promise regressions cover cancellation before IPC, cancellation after IPC handoff, success/error after replacement, error without replacement, unrelated-owner stops and ownership across engine status reports. Machine curve commits forward the upstream single-edit history metadata through the extracted automation panel. Existing compact graph-history tests and Machine commit/undo/redo tests cover BSB state and editor identity preservation.


## Compact history ownership

Machine interface and preset patches use the existing owner-only BSB history preparation path.
It clones the affected Machine, applies the existing validated Machine patch, and records the
shared graph delta. Widget selection remains transient: no history entry or whole-project copy.
Do not bypass output/reserved-control validation in this path. Unchanged score, instrument and
project text must not enter retained records. Small Machine edits must stay bounded independently
of unrelated project size; grouped control updates retain endpoints rather than every publication.
All output/source/instrument/control/preset/automation edit families require bounded-byte and
undo/redo evidence; shared Instances must retain their canonical owner and editor identities.
