# Data model — Clips panel and scene authoring

## Project model

| Entity | Fields and invariants | Owner and lifetime |
| --- | --- | --- |
| Clips | Ordered scenes and the project’s launch quantization and launch mode. Store the section when scenes exist or either launch setting differs from its default. | One `BlueData` project. History and full-project copies include it. |
| Scene | Fresh stable ID, nonblank display name, RGB color, sparse cells. Display names may repeat. New rows append as “Scene N” using the first unused positive N and the existing neutral palette color. A duplicate follows its source, with a fresh ID and a “ copy” suffix. | Clips owns row order. An empty row remains meaningful, including after the final Track is removed. |
| Track address | Existing root Track group ID and Track ID, both nonempty, resolved as a pair. A cell address adds the scene ID. At most one cell per pair per scene. | The Score owns Tracks, instruments, note processing and mixer routing. A column is derived from its current owner. |
| Cell | Absent = Keep Playing. A stored Stop has no payload. An occupied cell has one Clip. Clear removes the stored cell. | Scene. New Tracks and new rows require no stored cells. |
| Clip | Stable clip ID, mode `oneShot` or `loop`, and exactly one owned Track item. A new source copy defaults to `oneShot`. Read/write name and color on that item as the single source of truth. Display the source type if its existing name is empty. | Cell. IDs of authored scenes and clips are unique within their respective project-wide domains. A Score object ID or LiveObject ID is a source locator only. |
| Track item | Track-compatible SoundObject or file-backed AudioClip, clip-local outer start zero, authored duration finite and positive in the project's Score time context. A full copy preserves its typed duration. An Instance resolves to an eligible project-library definition. | The clip owns mutable wrapper/content. Project library and referenced files retain their normal ownership. |
| Placement preview | Document ID, session/revision, scene and optional clip identity, captured start in beats, chosen positive span, per-Track intervals/counts, partial information and blockers. One operation ID for confirmation and retries. | Window edit session. Discard on cancel, stale revision, closure or project replacement. No persistence or history entry. |
| Running clip | Main associates the authored clip ID and Track address with a fresh session-local launch instance. Native retains its clock origin, queued start or stop, playing state and owned voices across revisions with the same instance. | One realtime Clips performance. This state is absent from XML, history, Score export and Blue Live. |

Use the host-neutral existing UUID generator for authored IDs. On load treat nonempty IDs as opaque and case-sensitive. Preserve existing Score Track IDs in their original form. Generate new identities for explicit scene and clip duplicates, including clip children of a duplicate scene. History and project snapshot copies preserve the existing authored identities.

## Copy and reference ownership

1. Resolve the selected item in the canonical project. Score supplies an exact-revision Track/item identity. Blue Live supplies the individual LiveObject ID. A replace or copy-to-another-scene supplies the expected destination state. Reject ambiguous owners and cyclic/unresolved library links.
2. Use the native copy for the concrete Track item. Reset only its outer Score position on entry to Clips. Preserve local events, source offsets, native inner loops, processor chains and typed durations. Clip display name and color initially come from that copy. Two clip wrappers around the same Instance target or file are independent.
3. Reopening loads embedded Instances through the project's single reference map. `BlueData.cloneProject` must rebind clip Instances to the copied library. History forks preserve clip IDs and restore the correct library object on undo/redo. A Track copy constructor can retain its ID, so never duplicate an entire Track to copy a clip.
4. For library replace/remove, include clip uses in the existing dependency review and capture every affected project root. If the replacement invalidates Track admission, reject before any edit. An explicitly accepted removal of dependent clip uses clears those cells to Keep Playing. Undo restores the identical Clip IDs and bindings.
5. Expose clip-owned media to existing authorized project media queries. Resolve relative paths with the same project directory and existing filesystem policy as the corresponding Track item. A Save As must preserve the same resource under the app’s normal Score path policy. Dormant audio and tuning/script resources stay out of Score/Blue Live execution preparation. Do not alter source files on copy, undo or delete.

## Project transitions

| Action | State transition and history |
| --- | --- |
| Open panel / select / edit preview | Window state only. Closing, replacing projects, or receiving a stale async reply cannot mutate a document. |
| New, duplicate, rename, color, move, remove scene | One labeled Clips history entry per gesture. Reordering changes row order only. Replacing a cell creates a fresh clip ID. Renaming, recoloring or changing mode keeps the ID. A no-op creates no entry. |
| Stop / clear / copy / duplicate clip | A complete old cell becomes the complete new cell in one entry. Duplicate is limited to another scene on the same Track. Preserve the source. Restore occupied targets exactly on undo. |
| Create and edit in the bin | Allocate one clip and one registered Track item at local beat zero. Undo restores the initial empty or Stop bin. Editing targets the same owning clip ID through project history. Opening the editor and choosing a destination are window state. |
| Add, rename, reorder or remove Track/group | Add creates a neutral column. Rename/reorder derives the new header/order from the Score. Every removal path, including a range or group, removes only corresponding cells in the same structural history action. Undo restores the same original IDs. |
| Preview → confirm | Main validates the captured version, computes the same spans again, prepares all objects and publishes one Score mutation. Applying the same operation ID twice yields one logical edit. A fresh request against a stale revision fails. |
| Save / undo / redo during ordinary Score playback | Dirty state follows the history savepoint. Clips-only operations have zero audible effect on Score. Score placements take the existing Score structural reconciliation path on commit, undo and redo. Mixed operations retain all real Score and library effects. |
| Edit during Clips playback | A looping instance finishes the current pass, then adopts the latest admitted notes and duration at its own wrap. Undo and Redo follow the same rule. An empty edited cycle preserves the clock. A One-shot uses its launch snapshot. Deleting the playing clip, scene or Track releases its instance. Undo restores its content, ready for an explicit launch. |

The accepted project grammar and diagnostic policy are in the [XML contract](contracts/project-xml.md). The [authoring and placement contract](contracts/authoring-and-placement.md) defines the cross-window commands and timing.
