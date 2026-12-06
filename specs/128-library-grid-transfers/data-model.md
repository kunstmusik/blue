# Data model — Library and grid transfers

## Stored project objects

| Object | Identity and relationships | Transfer invariant |
| --- | --- | --- |
| Scene | Stable scene ID and order in `BlueData.getClips()` | Reorder moves the same scene before a sibling ID or to the end. Its cells keep their original addresses. |
| Bin | Scene ID, root Track group ID, Track ID | Missing cell means Keep Playing. A Stop has no item or clip ID. All three states can be destinations. Only a populated clip is a bin transfer source. |
| Clip | Unique clip ID, mode, owned Track item with bin-local start zero | Move preserves ID, editable item and mode. Copy allocates a fresh clip ID and duplication identities where the item type supports them. Name and color belong to the stored item. |
| Project definition and Instance | One member of the active SoundObject Library and a distinct placement wrapper referencing it | Resolve the library ID to the selected member in the current project. Keep the same canonical target across multiple authored Instances, history and deserialization. Each wrapper retains local duration, name, color and processing. |
| Independent SoundObject | A fresh editable object in the bin | Later changes to its source entry cannot mutate it. Intentional nested references in a project object keep their targets. A user resource must be independently loadable and all dependencies valid under the existing resource contract. |
| Score item | Editable item snapshot in the Score clipboard. **Copy to Clips…** uses the existing `TrackItemRef` with root group, Track and item identity. | Both Score copy workflows create a One-shot at zero. Clipboard Paste permits any eligible bin, and **Copy to Clips…** uses the owning Track. Clips → Score assigns fresh Score placement identities and sets their actual start times. |
| AudioClip | Owned excerpt and playback settings referencing media | Copy excerpt, offsets, playback direction, stretch/sync mode and related existing settings. Preserve resolved media identity through the existing host path and Save As rules. |

The existing Clips version 1, Track item and Instance XML represent every durable outcome. No transfer ID, clipboard state, preview token or source-library provenance label is saved. An existing project with no Clips or no root Tracks can open and save under its current rules. Independent resources from disk, Library and BlueShare continue through their existing loaders. [Clips XML](../../packages/blue-data/src/clips/clips-xml.ts) · [Instance XML](../../packages/blue-data/src/sound-objects/instance.ts)

## Transient sources, destinations and owners

| Value | Owner | Fields and validation |
| --- | --- | --- |
| Library source | Existing Library service in main | Revisioned user item key or current project-shared key, with existing drag handle or Library clipboard reference. Resolve support, scope and dependencies before choosing the allowed materialization. |
| Workbench transfer | Shared workbench renderer for one gesture | Opaque transfer ID plus kind. The short-lived source record captures document ID, session and revision plus a Library drag handle, bin address with observed clip ID, or scene ID. No model objects or resource payloads cross native drag data. |
| Direct Score copy | Score command and Clips destination picker | A `TrackItemRef` captures the exact root Track item for **Copy to Clips…**. The picker observes the target bin on the owning Track and submits it at the captured revision. |
| Bin destination | Target view observes, main verifies | Document/session/revision, scene ID, a full `TrackRef` and expected `keep`, `stop` or `clip(id)`. Both ends of a move/copy must resolve in the same document and revision. |
| Paste origin | Workbench clipboard actions | Last explicit copy/cut generation and kind. Score/Clips keeps its item clipboard, Library keeps its existing key/buffer. Async hydration may update the initiating generation only. A Library paste that needs a live definition requires its current project member. |
| Drop beat and proposal | Target Score view presents, main plans and commits | Capture finite nonnegative beat from the Score canvas and current snap settings, source ID(s), optional positive span and project revision. Bind approval to the resolved beat, span and corresponding preview. |
| Sounding or queued launch | Existing Clips playback controller | Performed identity includes scene, group, Track and clip ID. An authoring move can retain the stored ID while removing this exact performed source. |

## State transitions and rejection

1. Gesture starts from an eligible source. Capture its address and revision before asynchronous work begins. The destination marker is transient and shows the action, Track, scene and any displaced occupant.
2. A valid drop claims one gesture for one destination. A bin edit submits the observed source and destination once. A Score drop transfers control to the receiving window’s placement dialog. Closing that dialog or its host before confirmation cancels the preview. Ordinary drag end can clear hover feedback without cancelling work already claimed. Unclaimed Escape, drag end, project replacement or host disposal clears the source.
3. A bin command captures the observed destination before asynchronous work. Paste binds to the current clipboard generation. **Copy to Clips…** binds to the exact root Track item. After pending edits settle, main rechecks document, source revision, membership and destination expectations before preparing the complete candidate. Reject an ambiguous address, stale source, incompatible object, invalid beat or conflicting occupant before publishing any mutation. Revalidate after asynchronous Library or media work.
4. History publishes one edit. A move clears the source and writes the destination atomically. A second delivery of the same operation cannot create a second copy. Redo restores the accepted IDs and copy contents even if the reusable source has since changed. Structural replay includes the project's definition library in its graph scope so a restored Instance points to the canonical member even when no other placement refers to it. Restoring a previous cell never restarts it.
5. Editing either beat or span invalidates a Score proposal. Refresh against the same document, source and displayed parameters. A project switch discards the proposal. Cancel, unchanged moves, stale completions and failed confirmations produce no history entry.
