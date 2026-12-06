# Research decisions — Library and grid transfers

Reviewed the clip-launcher worktree at `310512e64`. The source, grid and Score investigations were independent. The project already has the object types, history paths and placement rules needed for all four stories.

## 1. Choose copy or link from the source

**Decision.** Resolve the Library item in main. A User Libraries SoundObject yields an independent duplication. A `projectShared` SoundObject yields `createSharedSoundObjectInstance` pointing to the active project’s definition. Offer the existing independent materialization through a deliberate **Paste Independent Copy** command. The renderer currently defaults the requested mode to independent. Leave it unspecified for ordinary bin transfers so the service can apply the correct source default. Existing Score and Blue Live destinations keep their own policies.

**Rationale.** Blue’s manual distinguishes reusable objects from shared definitions. The project adapter already resolves user resource XML, validates Scala tuning dependencies, checks project ownership and finds linked uses in Clips. `assertClipItem` validates duration, Track admission and nested Instance membership and cycles. Some storable objects cannot currently launch. A user resource carrying an unresolved foreign reference cannot become a link by matching a local ID or name. [Library manual](../../docs/manual/soundobject-library.qmd) · [Library service](../../packages/blue-app/src/main/unified-library/service.ts) · [Project adapter](../../packages/blue-app/src/main/unified-library/project-adapter.ts) · [Clip admission](../../packages/blue-data/src/clips/clip-copy.ts)

**Parity evidence.** At Java revision `3ca3f40579c48a023299a68130d8ab6b9e950974`, the project SoundObject Library’s Copy action duplicates the definition and Copy Instance constructs a wrapper around that exact object. Java’s Instance writer stores `soundObjectReference/@soundObjectLibraryID` and its loader resolves that ID against the object-reference map. Blue 3’s existing creation helper supplies the placement name, color and subjective duration. Keep Blue 3’s existing time semantics and Clips’ zero local start. No Java implementation is incorporated. [Java Library actions](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-ui-core/src/main/java/blue/ui/core/score/layers/soundObject/library/SoundObjectLibraryTopComponent.java) · [Java Instance reader and writer](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/soundObject/Instance.java) · [Blue transfer helpers](../../packages/blue-data/src/libraries/library-transfer.ts)

**History evidence.** The existing typed Clips patch includes `sObjLib` in its graph roots when project definitions exist. The graph delta resolves object identity from those roots. The Library adapter must likewise scope both `clips` and `sObjLib` for bin insertion, even when it only changes Clips. This keeps a project’s first linked bin and a displaced last Instance attached to the existing definition on commit and replay. [Patch history scope](../../packages/blue-app/src/main/project-history-bsb.ts) · [Graph fork and replay](../../packages/blue-app/src/main/project-history-graph.ts)

**Alternatives considered.** An unconditional chooser adds a decision to every drop. Linking a User Libraries item would give a project a machine-specific musical dependency. Interning each user copy in Project SoundObjects would accumulate definitions and change the meaning of an ordinary copy.

## 2. Route Paste by the musician’s last explicit copy

**Decision.** Keep both existing payload owners. Record which explicit Library or Score/Clips copy/cut initiated the current bin paste and give that action a sequence. A Score copy can asynchronously populate both clipboard representations. Its later hydration keeps the original sequence and Score provenance. An actual new Library copy takes priority. A stale completion or changed source cannot trigger a paste from an older clipboard.

**Rationale.** Library copy already carries a revisioned key. Score/Clips copy can carry an existing Instance wrapper, selection cardinality and clip mode that Library export would discard. The two workbench windows share renderer state. A small origin/sequence for bin Paste resolves ambiguity without replacing other application clipboards. A removed project definition in a cut buffer cannot provide a new link. [Library clipboard](../../packages/blue-app/src/renderer/stores/library-store.ts) · [Score clipboard](../../packages/blue-app/src/renderer/stores/score-selection-store.ts) · [Track copy and hydration](../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx)

**Alternatives considered.** Always preferring a nonempty clipboard can paste yesterday’s material. Wall-clock timestamps leave races between hydration and deliberate copying. Separate keyboard shortcuts for the two clipboards would penalize the normal Paste path.

## 3. Transfer a grid clip in one project operation

**Decision.** Add one validated Clips patch for move/copy with stable source and destination. Move preserves stored identity. Copy duplicates editable content, reserves a new clip ID, and preserves intended media and Instance targets. Reorder by calling the existing `moveScene(id, beforeSceneId)` operation. Use the ordinary immediate bin replacement after displaying the specific displaced clip or Stop.

**Rationale.** `Clips` enforces unique clip IDs and models Keep Playing as an absent cell. A move clears the source inside the private history candidate before setting the destination. `ClipPlaybackController.onProjectEdit` detects disappearance by scene, group, Track and clip ID. It can retire moved or displaced applied/queued voices while a reorder keeps an existing origin valid. Stale editors include the old address. [Clips model](../../packages/blue-data/src/clips/clips.ts) · [Patch application](../../packages/blue-app/src/shared/project-editor/patch-clips.ts) · [Runtime reconciliation](../../packages/blue-app/src/main/clip-playback.ts)

**Alternatives considered.** Existing Cut then Paste produces two history steps and a new clip identity. A live voice handoff to the destination Track would change routing mid-performance and belongs to transport design.

## 4. Reuse Score copy and placement

**Decision updated 2026-12-06.** Bring Score material into Clips through ordinary **Copy** and **Paste** or the existing **Copy to Clips…** command. Paste uses the editable Score clipboard item in any eligible bin. **Copy to Clips…** uses `copyScore` on the source root Track. For Clips material going to Score, reuse `prepareClipPlacement` and the existing `place` patch. Pass a snapped pointer beat to the placement dialog or initialize it from the normal playhead command. Accept an explicitly entered beat and make a new preview before confirmation.

**Rationale.** A Track item reference disambiguates duplicate names and checks the item identity at the observed revision. The placement planner already understands mixed beat/second durations, Loop versus One-shot, half-open intervals, faithful partials and an upper bound of 100,000 placements. The existing host path relocates media references at the Score/Clips boundary. The canvas already resolves scrolled local coordinates and floor-snaps dropped content to the Score grid. [Track drop geometry](../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx) · [Placement planner](../../packages/blue-data/src/clips/scene-placement.ts) · [Host media relocation](../../packages/blue-app/src/main/clip-media-paths.ts) · [Placement dialog](../../packages/blue-app/src/renderer/components/workbench/panels/clips/ScenePlacementDialog.tsx)

**Alternatives considered.** The initial design added a dedicated Score drag handle. The revised workflow uses the two existing copy actions, which cover both free destination choice and precise same-Track routing while keeping Score’s pointer surface dedicated to editing. The existing placement planner continues to own duration, repetition and collision rules for Clips going to Score.

## 5. Keep transfer gestures separate from editing and performance

**Decision.** Use the existing opaque Library drag descriptor and main transfer preview. Use a native drag with a small, typed workbench descriptor for a bin or scene. Dockview popouts share the workbench renderer, so one short-lived gesture record can supply the authoritative renderer-side source and suppress late events across host documents. Main validates the actual document and targets for every mutation. Keep audio-file and File Manager drops on their current paths.

**Rationale.** The Score canvas owns pointer gestures for move, resize, slip, fades and marquee. Its existing Copy and **Copy to Clips…** commands bring selected material into Clips. A clip’s body and scene name can initiate native transfer while their launch and stop controls remain separate. Protected dragover data may expose only types. An unclaimed native drag may legitimately cross a window boundary, while a terminal cancellation or closed host must release its state. [Host window conventions](../../docs/popout-popup-conventions.md) · [Library drag lifecycle](../../packages/blue-app/src/main/unified-library/drag-session-service.ts) · [Clip controls](../../packages/blue-app/src/renderer/components/workbench/panels/clips/ClipBin.tsx)

**Alternatives considered.** A pointer session tied to the origin document cannot deliver a native cross-window drop. Passing full object XML on every drag duplicates library resolution and loses provenance. A new drag IPC registry for all workbench gestures adds another owner to a single shared renderer.

### Transfer lifecycle

| Current state | Event | Owner and result |
| --- | --- | --- |
| Idle | Native drag starts | The workbench renderer records the source, project revision and origin window. The internal payload carries a version, source kind and opaque ID. |
| Dragging | Enter or leave a compatible target | The receiving panel displays the operation and the observed destination. Protected dragover uses the MIME type and workbench record. Focus can cross windows during the native gesture. |
| Dragging | Escape, participating window closes, project changes, source ends, or a competing drag starts | The workbench gesture releases its host listeners and hover feedback on Escape or the first close signal, including `beforeunload`. No history or transport request is submitted. |
| Dragging | The first valid target claims a drop | The workbench record releases its listeners. The receiving panel owns the pending transfer or dialog. A second drop and late source dragend have no authority. |
| Library drag | Clips resolves a claimed transfer or rejects the drop | The receiving panel reports the acknowledged copy, link, or failure back to the source. Native drag-end feedback remains responsible for unclaimed cancellation. A new interaction or changed destination clears feedback for the superseded transfer. |
| Claimed | Receiving window closes before submission | The receiving panel invalidates pending work and ignores a late preview. A history commit already sent follows the normal acknowledgement path. |
| Placement preview | The beat or span is edited, or the project changes | The dialog discards confirmation authority. Refresh uses the same source and entered beat. One operation ID identifies the displayed proposal through confirmation or retry. |
| Destination dialog | A transfer publishes while its receipt is in flight | The dialog stays mounted until the command resolves, then the grid focuses the exact destination. A stale source or destination blocks a submission. |
