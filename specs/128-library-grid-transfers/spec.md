# Library and grid transfers

**Spec 128** · **Branch** `codex/clip-launcher` · **Created** 2026-12-06 · **Status** Implemented and verified

A composer can bring a reusable phrase into Clips, arrange variations across scenes and Tracks, and place a passage in Score. The source of a Library SoundObject determines what the musician gets. **User Libraries** supplies independent material. **Project SoundObjects** supplies a linked **Instance** of a definition in the open project.

Score supports **Copy** and bin **Paste** across eligible Tracks and **Copy to Clips…** on the item's own Track. Dragging a clip or scene from Clips to Score previews placement at the selected beat. These workflows passed native desktop checks on macOS, Windows and Linux. [Acceptance results](quickstart.md#native-desktop-acceptance)

## User Scenarios & Testing

### User Story 1 — Bring a Library SoundObject into a bin (P1)

A composer keeps drum phrases in User Libraries and a bass motif in Project SoundObjects. Dropping either onto a bin should do the musically expected thing in one gesture. This is the first deliverable because it lets existing collections populate an empty launcher.

**Independent test.** Drop the same user phrase twice and paste the same project motif twice. Edit the sources, then save and reopen the project.

1. Drag or Copy and Paste a User Libraries SoundObject into two bins. Each starts as a One-shot at its own beginning. Editing the first copy or renaming, editing or removing the reusable entry leaves the other copy intact.
2. Copy one definition from Project SoundObjects and paste it into two bins. Each bin gets a fresh Instance of the exact selected definition. Change notes in the definition and both linked uses play the revised phrase on their next eligible playback. Change one bin’s name, color or Loop setting and only that bin changes. The links survive save and reopen.
3. Choose **Paste Independent Copy** after copying a project definition when a variation should diverge. Later edits to the definition leave that copy’s own material intact. Intentional links already inside a copied object retain their normal project meaning.
4. With an older Score item on the clipboard, copy a project definition, focus a bin and press Paste. The link wins. Copy a Score item afterwards and Paste uses the Score item. An incompatible, stale or removed selection explains the problem and leaves the bin intact. Dragging leaves the clipboard available for its next paste.

### User Story 2 — Rearrange clips and scenes (P2)

A composer can move a drum loop from Verse to Chorus or copy it to a different Track to try another instrument. Reordering scenes changes performance order while keeping each row’s contents together.

**Independent test.** Move a loop across two same-named Tracks in different groups onto a Stop, copy it back to another scene and reorder the scenes. Undo and redo each action.

1. A plain bin drag moves one populated clip. Its source becomes Keep Playing and its destination keeps its identity, musical material, name, color and playback mode. A copy gesture or **Copy to bin** leaves the source intact and creates a distinct editable clip. **Move to bin** provides the same move from the keyboard.
2. A drop over a clip or Stop clearly identifies what will be replaced. Completing the drop replaces that observed occupant immediately. Undo restores both cells in one step. Dropping back on the source or cancelling produces no edit.
3. Drag a scene header before another scene or to the end. Its identity, markers, Track assignments and clips follow it. The existing keyboard-accessible reorder commands produce the same order.
4. Move a queued or sounding clip or replace its bin. Its old launch is cancelled or retired through the existing Clips transport. The destination stays idle until launched. Copying a sounding clip and reordering its scene preserve the original performance. Undo restores the authored cells and does not replay a launch.

### User Story 3 — Copy a Score item into a scene (P2)

A composer can turn one Score item into a scene variation while the original arrangement stays in place. Use the shared **Copy** and **Paste** commands to choose any eligible bin, or **Copy to Clips…** on a root Track item to choose a scene on its own Track.

**Independent test.** Copy and paste a linked Score Instance and a tempo-synced AudioClip into bins on another Track. Repeat with **Copy to Clips…** and choose a scene on each item’s own Track. Inspect both originals, bin contents and references after undo, redo and reopening.

1. Copy one eligible Score item, then paste into the bin of your choice. The copy becomes a One-shot at local beat zero with the source’s duration and editable contents. An Instance retains its project definition. An AudioClip retains its media, excerpt and stretch settings. The source stays in Score, and Paste keeps the copied item available for another paste.
2. **Copy to Clips…** requires exactly one eligible item on a root Score Track. The scene picker identifies the owning Track, including when another Track has the same name. The command preserves the clipboard and writes to the chosen scene on the owning Track.
3. An unavailable or incompatible copied item, or a multi-item clipboard, gives a reason before the destination changes. Cancelling the scene picker leaves the project untouched. Moving, trimming, fading and slipping items within Score keep their usual behavior.

### User Story 4 — Place a clip or scene at a pointed Score beat (P3)

A composer can drag a clip or an entire scene to a beat on the arrangement and inspect the proposed Score material before writing it.

**Independent test.** Drop a scene with a one-bar Loop, a four-bar phrase and a One-shot at bar five. Check the beat, destination Tracks, repetition counts and overlaps before confirming.

1. Dropping a clip on its owning root Track or a scene on a root Track opens the existing placement preview at the pointer’s snapped Score beat. A scene keeps each populated cell on its own Track, including Tracks in other groups. Blank cells and Stops write nothing. A single clip over a different Track identifies the required Track.
2. The preview shows the insertion beat and editable span. A single clip defaults to one clip length and a scene to its longest clip. Loops, One-shots and partial tails follow the established placement rules. A keyboard user can open **Place in Score**, which starts at the playhead, and enter the same beat without seeking.
3. Touching an existing item boundary is allowed. A positive overlap or an unrepresentable tail on any participating Track blocks the complete placement. Cancelling changes nothing. Confirmation uses the displayed beat even if the playhead moves. A later project edit requires refreshing the preview. One Undo removes the entire confirmed pass.

### Edge cases

- Track and scene names can repeat. A rename, deletion, project switch or replacement of an observed bin during a transfer cannot redirect the action to a namesake.
- A foreign, missing or cyclic definition, an incompatible object, a folder, or an unusable Library resource gives a reason before either cell changes. A project with Tracks can author playable or currently unlaunchable material with the engine stopped or a Track unassigned.
- A source drag can begin in a detached panel and end in a docked one, or vice versa. Escape, closing a participating window before a drop is claimed or dismissing its placement preview leaves the project untouched. Repeated delivery causes no extra edit, launch, stop, editor opening or stale marker.
- Audio files dragged from the desktop or File Manager keep their established single-file import route. A file-backed AudioClip already on a Track is editable project material. Copying it preserves its media reference.

## Requirements

### Functional requirements

- **FR-001** Drag and Paste from User Libraries MUST create independent bin contents for each placement, without changing the reusable entry or adding a project definition.
- **FR-002** Drag and ordinary Paste of a current Project SoundObjects definition MUST create a new Instance of that precise definition. Both gestures MUST complete without a copy-mode question. **Paste Independent Copy** MUST offer an explicit variation for that source.
- **FR-003** Copying from either Library MUST accept a single Track-compatible SoundObject with valid dependencies and positive duration, initialize it as a One-shot at local beat zero and preserve its musical contents. A copied definition, linked placement, and underlying media must retain their established editing and sharing semantics.
- **FR-004** Focused-bin Paste MUST honor the most recent explicit SoundObject/Library clipboard action across participating windows, including an unavailable or incompatible latest selection. A failed paste MUST explain that selection. Drag, hover and background preparation MUST preserve the clipboard.
- **FR-005** Users MUST be able to move or copy a populated bin between any two existing scene/Track addresses in the open project by drag and by named keyboard-accessible commands. Move preserves the clip’s identity and clears the source. Copy creates a fresh identity and editable payload while retaining intentional definition and media references.
- **FR-006** Every transfer into a bin MUST show the action and destination, identify a displaced clip or Stop before commitment, and replace exactly the observed target. A same-bin move or copy and a reorder to the same position MUST leave history and content untouched.
- **FR-007** Users MUST be able to reorder a complete scene by drag or existing reorder commands while preserving each scene’s identity, contents and current sounding origins.
- **FR-008** A moved or displaced active or queued source MUST retire at its former address under existing Clips rules. Other sounding Tracks continue. Copy, reorder, Undo and Redo MUST never launch the destination.
- **FR-009** Score **Copy** followed by bin **Paste** MUST accept one supported item and allow any eligible bin. **Copy to Clips…** MUST accept one supported item on a root Score Track and offer scenes on its owning Track. Both paths MUST create a One-shot at local beat zero and preserve the original arrangement, intentional references, and AudioClip media, excerpt and stretch settings. Paste and **Copy to Clips…** MUST leave the clipboard available for reuse.
- **FR-010** Dropping a bin or scene onto Score MUST preview its finite placement at the pointer’s Score beat using the current Score snap setting. The keyboard command MUST offer the same beat and span choices. Each source MUST map to its owning root Track.
- **FR-011** Score placement MUST keep existing independent clip lengths, repetition, faithful trim, media resolution and collision rules. Preview and cancel are transient. Confirm MUST commit the entire displayed proposal once against the same project revision, or request a refreshed preview.
- **FR-012** Each completed transfer or reorder MUST be one named Undo step. Undo and Redo MUST restore exact contents, order, identities, links and saved/dirty state. Invalid, stale, duplicate and cancelled requests MUST cause no partial edit.
- **FR-013** Docked and detached windows MUST support the specified gestures and keyboard commands, accessible action and destination or rejection feedback, and predictable focus. A transfer MUST coexist with editing, selection, launch/stop controls, scene navigation and existing file drops.
- **FR-014** Saved projects MUST reopen with the same copied material, linked definitions, AudioClip settings and media identity. Existing Score clipboard, Blue Live workflows, projects with no Tracks and library definition usage/deletion rules MUST retain their established behavior.

### Existing behavior & data compatibility

The reusable Library is available across projects. Project SoundObjects owns definitions saved with one project. Java Blue defines independent copies and linked Instances. Blue 3 already stores these objects in Clips, resolves links when reopening a project, and accounts for linked bins when a definition is edited or deleted. This feature applies those meanings to direct launcher transfers. The existing Score placement mode chooser keeps its current behavior. [SoundObject Library manual](../../docs/manual/soundobject-library.qmd) · [Clips authoring and placement](../125-clips-scene-authoring/contracts/authoring-and-placement.md)

The project owns scenes, clips, Score items and project definitions. Transfer gestures, clipboard choice, selection, previews and performance feedback are transient. The saved representation and legacy loading rules remain sufficient. Every durable transfer goes through project Undo and Redo. Existing Loop updates apply at an accepted wrap and sounding One-shots finish their captured material unless their source is removed. [AudioClip playback](../126-audio-clip-tempo-sync/contracts/playback.md) · [Launcher feedback](../127-launcher-controls-feedback/spec.md)

### Key entities

- A **bin** is the intersection of one scene and one Track in a particular Track group. Its state is Keep Playing, Stop or a stored clip.
- A **reusable SoundObject** belongs to User Libraries. A **project definition** belongs to Project SoundObjects. An **Instance** has its own placement and points to exactly one project definition.
- A **placement preview** identifies a clip or scene, a fixed insertion beat, a span and the Score items that would be written on their owning Tracks.

## Success criteria

- **SC-001** In a project saved and reopened with two reusable copies, two linked uses and one independent variation of a plain project motif, a musical edit to the motif reaches exactly the two linked uses. Editing either reusable copy changes only that copy.
- **SC-002** For moves and copies across scenes, Tracks and groups, undoing once restores both original cells, including a displaced Stop or clip. Redo restores the same accepted identities. Reordering a sounding scene preserves every sounding origin.
- **SC-003** Copying a linked Instance and a tempo-synced AudioClip through both Score workflows preserves both originals, the shared definition and the same audio excerpt through save and reopen. Paste can choose another eligible Track. **Copy to Clips…** writes to the item’s own root Track even when Track names repeat. An obsolete direct command or an unavailable, incompatible or multi-item clipboard writes zero items.
- **SC-004** The four-bar acceptance scene in US4 yields four one-bar drum placements, one four-bar phrase and one One-shot. Pointer and keyboard placement yield the same items at the same beat. A single collision blocks all six.
- **SC-005** Each story can be completed using only the keyboard and with the panels in separate workbench windows. Across cancelled, stale and repeated inputs there are zero unexpected history entries, transport actions or clipboard substitutions.

## Assumptions and scope

Plain grid drag moves. Option-drag on macOS or Ctrl-drag on Windows/Linux copies. The target shows the action before release. A Library drag always uses its source default. Stop and Keep Playing retain their existing cell controls and can be replaced by incoming material. Native authoring drags originate from one Library SoundObject, one populated bin or one scene header. Score items enter Clips through **Copy** and **Paste** or **Copy to Clips…**. Multi-file or multi-item distribution, simultaneous Score/Clips transport, performance capture and recording belong to later work.
