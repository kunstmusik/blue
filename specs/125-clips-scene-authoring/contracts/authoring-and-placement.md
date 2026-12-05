# Contract — Authoring commands and Score placement

## Workbench and document bridge

Register `ClipsTopComponent` as a peer editor. Use root Score group/Track IDs for columns. Reuse the existing Score Manager add workflow. Create a Track group with one Track if none exists, or add one Track to the first existing empty Track group in Score order. Expose scene creation even with zero Tracks. Focus a new row or the first valid neighbor after a deletion. Provide row/column arrow navigation, cell and scene action menus operable by keyboard, labelled inputs, inline conflict text, Escape to cancel, and host-window dialog/menu ownership in docked and detached panels.

Publish a serializable Clips projection with row IDs/order/names/colors and sparse keyed cell summaries (including clip ID, type, name, color, duration and mode). Display headers from the Score snapshot. No mutable model objects or copied media cross the renderer boundary. Reuse project history's document ID, operation ID, context sequence and expected revision. Carry the existing project session fence on Track/item refs. Use tagged, strictly validated commands.

| Intent | Input beyond the document context | Result / history label example |
| --- | --- | --- |
| Create, update, move, duplicate, remove scene | Scene ID, changed fields, or stable before/after scene ID for order. Use canonical IDs on create. | Updated row or actionable stale-target reason. “Duplicate scene” is one entry including every child cell. |
| Set Stop, clear, edit clip, duplicate clip | Scene ID + Track pair, expected prior cell/clip ID. Metadata edits choose name, color or mode. Duplicate supplies another scene on this Track. | “Set clip to Loop”, “Clear clip slot”, or “Duplicate clip”. No-op returns existing revision. |
| Create SoundObject in bin | Scene ID, Track address, observed empty or Stop state and registered SoundObject type. Main validates the address and Track's admission rules. | A fresh clip containing the new item. One Undo restores the previous bin. Redo restores its identities. |
| Cut, Copy, Paste | Read the selected item as independent XML on the shared Score clipboard. Paste validates the item against the current library and Track and requires the observed slot and a fresh clip ID. Replace an observed clip or Stop in the same Paste operation. | Copy is transient. Cut clears the source in one step. Paste commits one independent object with a new ID. |
| Copy to Clips | One `TrackItemRef` with object identity, or one Blue Live `liveObjectId`, plus scene/Track destination. Require identical Track for Score source. | “Copy Score item to Clips” or “Copy Blue Live object to Clips”. Choosing Copy or Duplicate in the destination picker replaces the observed target in one undoable step. Preserve clipboard, routing and source state. |
| Preview placement | Scene ID, optional clip ID, captured insertion beat and optional duration in beats. | Read-only response with IDs/revision, half-open span, per-Track names/counts/occupied intervals, partials and actionable blockers. No engine or history call. |
| Place in Score | The same logical selection, start, duration and exact preview revision, through one `ProjectHistory` operation. | “Place scene in Score” or “Place clip in Score”. Main recomputes the proposal, validates and prepares every item before any public change. Return resulting revision and placement IDs or blockers. |

Main resolves canonical inputs. Ignore a stale asynchronous reply in the window if the document, current selection or pending preview changed. A close/project switch dismisses the preview. Editing a duration invalidates the old proposal. Project edits during preview require refreshing it. Transport movement alone does not invalidate it. Existing history retry behavior or the revision fence prevents duplicate writes after a lost response. Never automatically replay a stale request against a newer project.

The Clips panel owns keyboard focus for its grid and portaled UI in the hosting window. Replacing the project retires the keyed grid and its transient actions without writing project history.

### Bin gestures

| Target and gesture | Result |
| --- | --- |
| Single click on an empty or marked bin | Toggle its persistent Stop marker. |
| Double-click on the empty or marked body | Create a PianoRoll, then open that clip's editor after the document accepts the creation. |
| Right-click on the empty or marked bin | Open the SoundObject chooser at that bin. Dismissal makes no edit. |
| Single or double-click on an occupied body | Select the clip or open its existing editor. Both leave playback alone. |

The originating panel previews a body click immediately and holds its single-click edit for up to one second. A native second press within that window cancels the toggle and double-click creates the PianoRoll. A late second press after settlement leaves the first edit intact. The narrow control and keyboard activation commit directly. Save, Undo, Redo and launch settle outstanding edits first. Opening a context menu, cancelling the gesture, retiring the bin or switching the project invalidates pending work for it. Resolve the bin against its captured document and Track identities at commit. The creation and editor actions have keyboard equivalents in the host window.

| Focus before replacement | Focus in the hosting window afterwards |
| --- | --- |
| Clips grid or popup, replacement has scenes | First scene action in the replacement grid, if removing the focused element left focus on the document body. |
| Clips grid or popup, replacement is empty | Create Scene under the same condition. |
| Another panel or window | Remains with its current owner. |

Within the same document, losing a selected Track or scene recovers the grid selection
at the scene action, a surviving neighbor, or Create Scene. Clips moves keyboard focus
when its focused control was removed and focus fell back to the hosting document body.
A move to another control clears the previous focus record. Create Scene can receive
focus during a pending Clips commit and accepts activation once that commit settles.

The Score and scene menus show the reason beside a disabled Copy or Move command.
Keyboard focus can reach the command and its description in either window. Activating
it leaves the menu open and the selection intact. When the Score picker closes,
it returns focus to its opener in the originating window. If a project update removed
the opener, the Track group canvas receives focus and Tab reaches its next item.

## Clips playback and launch quantization

The occupied bin's leading button launches that clip or stops its currently playing instance. A scene launch submits one coherent set of changes. Each occupied bin starts a fresh instance at the position selected by the launch mode. A Stop marker removes the current instance on that Track. An absent cell carries its existing instance through with its phase intact. Relaunching a scene retriggers its occupied bins. These actions affect transient performance state. The saved project, undo history, Score cursor and Blue Live performance remain independent.

Electron main owns one Clips performance for the active document. Each renderer sends a scene ID, optional clip ID and its document, session and revision. Main serializes actions from all windows, resolves the current cells, prepares the entire selection and publishes the complete desired set with a monotonic revision. An ineligible selection or rejected revision leaves the last applied set intact. An ambiguous publication that cannot be resolved stops that engine session and reports the failure. Project replacement and transport Stop invalidate queued requests and old engine replies. Removing a playing clip, scene or Track retires its instance. Undo restores authored content and the next launch uses it.

The client negotiates `runtime-score-clips-v5` and supplies the Blue-generated startup orchestra to stock Csound. Every cycle carries its own instance ID, duration, repetition mode and ordered numeric events in local beats. Blue Engine adopts the revision at one control-block boundary. The performance thread owns instance cursors and voice bindings. For a retained looping ID, main can submit new notes or duration. The audio thread finishes the current cycle and swaps in the latest accepted version at its wrap. The next cycle starts at that exact wrap, including across a duration change or a silent cycle. Removing the ID discards its queued edit. Other instances keep their phase. A new ID starts on the selected grid line and a removed ID releases only that instance's voices, including when two Tracks use the same instrument. A one-shot retires at its authored end. Windows project the native applied revision and its active and queued instance IDs. An empty set keeps the launcher ready for the next gesture until the user stops transport.

The first launch starts at beat zero. During playback the engine derives a shared downbeat or note subdivision from its audio frame. Scene replacements and Stop markers take effect together. A new request supersedes a waiting launch on its Track. Cancelling that launch keeps the outgoing instance. Transport Stop releases all voices and clears queued launches. The audio thread resolves a clock click against the actual downbeat. A late cancellation leaves the newly sounding clip in place. Changing the project grid affects subsequent requests. Clip updates use the existing wrap independently of launch quantization.

On each clip or scene request, main captures the project's launch mode and assigns a stable numeric key to each owning Track for the life of that Clips transport. Native derives the launch position on its performance thread. For Trigger from Start the entry beat is zero. For Legato from Project the reference is the position of the Clips transport at the scheduled boundary, including when quantization is None. For Legato from Clip the reference is the outgoing instance’s current local beat on each Track, including any loop wraps or committed duration edits. A waiting or completed instance cannot supply a phase. If the source ends or is stopped before a queued handoff, the incoming clip starts at zero. A second scene or clip launch on the same Track supersedes the previous queued instance.

For an incoming duration D, take the reference modulo D. An exact multiple starts at zero. Only this first pass is partial. Loop mode then plays full cycles and One-shot ends at the first clip end. SoundObject note-ons strictly before entry are skipped, including sustained notes with an earlier attack. An onset at entry fires exactly once. Blue’s file reader seeks into the recording and its authored fade curves. Global Stop discards the references. A blank scene cell preserves the sounding Track. Editing the launch mode leaves already queued and sounding instances intact.

Clips negotiates mixer metering at startup and sends the generated binding map for the canonical project strips through the realtime bridge. Stop and engine teardown reset the same meters as Score playback.

The launcher compiles enabled Track and Arrangement instruments with the ordinary realtime orchestra generator. This includes BlueSynthBuilder controls and string channels, host-backed instrument generators, project and instrument globals, tables, UDOs, always-on instruments, effects and sends. Run project Global Score at performance startup so instruments can depend on hand-authored tables and long-running effect notes, as they can in Blue Live. Clip notes target the emitted numeric instrument and carry their authored numeric p-fields, including a fractional p1. Csound evaluates the instrument code and its p-field defaults. Show an actual generator or Csound compiler diagnostic when startup fails. A missing or disabled note target gets a routing diagnostic.

Each numeric definition has one Blue-owned lifecycle callback. Blue Engine submits the note to the original definition and binds the resulting Csound instance to its clip for scoped release. Ordinary notes and helper instruments keep their normal ownership. Subsequent launches at the same document revision generate only clip events. A structural change to a running orchestra requires stopping and launching again.

The initial native profile supports stereo realtime output at 44.1 or 48 kHz, 64 samples per control block and a fixed project tempo. Controls start at their beat-zero values. The launcher schedules each selected clip independently of timeline notes and automation. A PianoRoll, explicit numeric GenericScore or a library Instance of either can supply finite notes. Finite Add and Multiply processing on p4/p5 is supported. A file-backed AudioClip uses a verified mono or stereo asset, its file offset, looping and fades at the source rate, with empty Track and Score note-processor chains. An older engine reports that it needs the compiled-instrument Clips capability. [Runtime Score](../../124-runtime-score-scheduling/spec.md)

## Timing and overlap

- Capture the same Score playhead used by Add Marker. It uses the live display beat while playing with a clock, otherwise the Score edit cursor (`renderStartTime`). Freeze this number on opening preview. Start must be finite and nonnegative. Span must be finite and positive. Its default is the longest participating authored extent, or the selected clip's extent.
- For each clip let `D` be its positive full subjective duration computed with the same Score `TimeContext` used to lay out Track items. The scene span is `[A, A + L)`. One-shot proposes only start `A`. Loop proposes `A + k × D` for nonnegative integers `k` whose start precedes the end. Compute from the shared anchor and ordinal, not cumulative additions. Validate that ends are finite, ordered and representable before allocation. Exact cycle boundaries produce no zero-length tail. Collapse only floating-point roundoff at the computed boundary, never a musical quantization or grid snap.
- Each full occurrence is an independent copy with a new Score identity at its calculated beat. Keep typed duration, source offsets, authored repeats and processing as on an ordinary Score placement. The outer Score start is explicitly in beats. The Score's existing conversions govern elapsed-time, frame and meter-based items, including its duration convention. A zero-fade file-backed AudioClip may be copied with just its final duration shortened to the remaining beats. Preserve file start, channel count, file looping, source duration and all other audio fields. This prefix rule works without reading the sample. For v1 all other partials block with the Track, the cut point and a suggested whole boundary. Never shorten a generic SoundObject with its duration setter because it can stretch or regenerate content.
- A placed item's authored media reference stays in Score and Clips. On project open and at render time, absolute clip paths and local `file:` URLs identify their intended native file. A missing clip appears once under its authored reference for relinking. Relative references use the normal media search. The render host supplies the resolved filename when it inspects the header and normalizes Windows separators for Csound's fourth score p-field. Escape quotes, dollar signs, carriage returns and line feeds in that field. A literal POSIX backslash produces a diagnostic to rename or relink, since Csound can open a different file for that spelling.
- Compare actual authored Score-block extents on the same Track. Two intervals overlap when each starts before the other's end. At a shared boundary, bound floating-point roundoff by the duration of the shorter item as well as the endpoint magnitude. This preserves decimal touching without hiding an interval that overlaps a material part of either item. Touching ends, unoccupied one-shot tails, other Tracks and both non-Clip states pass. Audible instrument release tails do not enlarge the editor's collision bounds. If existing bounds cannot be validated, the affected Track reports a blocker.
- Use a single document transaction with the existing history savepoint and score-object identity machinery. Two windows confirming against one revision yield at most one edit. On failure show all discovered conflicts and leave both document and history untouched. Successful placement, undo and redo must each reconcile an active Runtime Score through the existing Score path.

## Worked examples

| Scene and chosen span | Score result, relative to the captured beat |
| --- | --- |
| 4-beat Loop, 16-beat bass One-shot, 1-beat cymbal One-shot, Stop, Keep Playing. Span 16. | Drums start at 0, 4, 8 and 12. Bass and cymbal each start once at 0. Six placements on three Tracks. |
| 3-beat zero-fade audio Loop beside 4-beat One-shot. Span 4. | The audio Track contains a full `[0,3)` placement and a faithful `[3,4)` prefix. The source is still 3 beats. |
| 3-beat generative SoundObject Loop, 4-beat One-shot. Span 4. | Preview identifies the unsupported 1-beat prefix. With a user-chosen 6-beat span, the loop has two full copies and the one-shot keeps its 4-beat duration. |
| Existing Score block starts at 4, and the only proposed item on its Track ends at 4. | The adjacent block stays. Moving it to 3.5 blocks the whole operation. |
