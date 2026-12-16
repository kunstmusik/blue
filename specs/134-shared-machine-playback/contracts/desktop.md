# Desktop contract

Applies to FR-001–007 and FR-012–018. See the [state model](../data-model.md) and [engine receipts](engine.md).

## Request and status

- Keep the Project menu, Cmd/Ctrl+Shift+A and editor audition buttons. Capture selection IDs on invocation, flush pending patches, then resolve against the same document in main. No request on failed flush. Selection changes alone do not start or replace playback. Enable a newer request during preparation.
- Preserve `audition-score-objects` and the existing boolean preload adapter for callers. Add a typed request path `project-audio:audition` with operation start, cancel or exclusive, document ID, caller attempt ID and exactly one target for start or exclusive. The target is timeline IDs or an existing library session ID. Cancel names a pending request. Main assigns the authoritative sequence across windows. Ignore duplicate and stale attempts. Resolve a library session only through its existing owner and disposable preview copy. Do not treat a library ID as a timeline placement.
- `project-audio:machine-apply` takes document ID, canonical editor target, expected source revision and attempt ID. Validate that the submitting main or detached editor owns that target. Never accept renderer-supplied compiled text, runtime handles, paths or document graphs. Validate shape, project fence and permitted sender for both handlers, including the older adapter.
- Return a serializable result containing attempt, request, disposition (accepted, rejected, cancelled, superseded or unavailable) and optional object, dependency, reason and recovery. The boolean adapter means accepted. Acknowledged preparation alone is insufficient. Project Audio status supplies ordered pending request, sounding run, current mode, preview position, project anchor, availability and Machine application status. Represent native 64-bit IDs as decimal strings. Initial read and pushed snapshots share one order fence. Reset only for the correct document and generation.
- Keep the active clock and controls through preparation. Display “Preparing audition” separately. Show “Auditioning” on actual takeover. Failures preserve the sounding state even when an invoke settles late. Show the object and corrective action, including a restart reason. The project ruler retains the user-set start. Route Stop to the current owner. Disable project-only seek, loop transport changes and Clip launch during audition with a reason. Play prepares a return to the project. Editing the project start remains possible.

## Main ownership

1. A request acquires a scoped use from ProjectAudioCoordinator. SharedProjectPlayback owns the staged candidate and separate project revision. Cold start prepares the required installed program without running unselected Score generators. Join an eligible ready host without closing it. Distinguish a compatible idle event host from a parked intact Score or an incompatible Live-only host.
2. Cancel older preparation on replacement and recheck fences after user decisions, execution, media, compilation and transport operations. Resolve current routing against the accepted project program. An unrelated edit can advance the return Score. A conflicting dependency invalidates staged work. Keep accepted selection geometry unchanged.
3. At takeover project the native receipt to all windows, clear stale Clip feedback and retain prior leases until retirement. A new Stop supersedes pending work and stops current sequencing. Pause during preparation affects the old run. While auditioning, Stop or Play is available in place of pause/resume. Never resume previous Clips. Always On or explicit Power outlives completion. Idle Render on Play closes after last use and tail.
4. On unsupported material, preserve the running performance. Offer “Render selection separately” only while idle with no active input, Repeat, occupied release, disk render, freeze or pending owner. Explain the audio interruption, require explicit choice and recheck idleness and session after confirmation. Cancel on dismissal. Use existing exclusive handoff, restore prior lifetime on exit and retain failed-release protection. Never retry generators silently. A failed host close retains the retry handle and media even on partial startup.

### Audition transport ordering

| Owner and state | Event | Transition and cleanup |
| --- | --- | --- |
| Renderer settling editors for an audition | New Play | Cancel an unsent audition locally. Follow an already dispatched preview if it becomes audible during Play. |
| Looping Csound Score finishing during Play or host replacement | Stop | Disarm automatic restart before waiting for the Play receipt. Check again after retiring the single-run host. Preserve the selected audio lifetime. |
| F9 or Space during participating Score playback | Pending preview | Issue Stop immediately, before any edit flush. Preserve resume, join and return actions for paused playback, Clips and sounding previews. |
| Renderer waiting for editor patches | Stop, project switch or new intent | Keep Stop available during the single edit flush. Discard the delayed Play even when the lifecycle remains idle. If the same preview starts without a newer intent, Play joins the Score. If the preview finishes, Play starts the Score. A fresh Play issued after Stop waits for cleanup. |
| OSC router with queued or active Play | OSC Stop | Skip earlier unstarted Plays. Interrupt an active Play immediately. Keep subsequent commands behind cleanup and preserve the order of marker and rewind edits. |
| Main awaiting a native Play or return receipt | Stop | Revoke the start, then read the admitted run after the native reply and coordinator refresh. Stop only the current owner and generation. An inactive host can confirm a cancelled startup without transitioning through playing. |
| Main waiting for confirmation | Replacement, dismissal or Stop | Discard the old response. Recheck the project and device before yielding. |
| Main releasing the device or starting an approved render | Conflicting selection | Decline the new start and retain the original window, attempt and editor owner. |
| Main releasing the device or starting an approved render | External Stop or matching cancel | Invalidate the request before waiting for teardown. An internal handoff stop retains the request. A stopped engine with no terminal poller reports completion directly. |
| Main waiting to return to the Score | External Stop or project replacement | Do not reopen the device or start a new Score after the old render closes. |

## Machine editing

Keep existing typed document patches, project library bindings and semantic history labels. Distinguish fixed numeric or string controls, automated controls, generation substitutions and definition dependencies. Coalesce a preset into one validated batch. Playback-capable changes fan out without attacks, with enabled automation authoritative at its current phase. Generation substitutions take effect on the next eligible generation. Show pending instrument text separately. Apply to Audio flushes edits, stages the exact revision and reports acceptance only after native adoption. Show an accessible pending/applied/error indication and recovery in main and detached editors.

All session paths, including a new selection, seek, Live and Clips, use the accepted source overlay. First admission of a newly inserted Machine establishes its initial sound. Later source typing stays out of preparation until Apply. A fresh session starts from authored content. An existing sustained voice keeps its old definition and compatible live controls. Undo/redo reconciles accepted sound changes via the corresponding history edge and leaves unrelated drafts pending. A failed reconciliation shows the mismatch and offers retry. No Apply or preview history entry. Preserve the existing direct evaluation path separately.

## Live and Clips

Enable all modes consistently for Live placement, linked replacement, mode changes, saving and reopening once supported. Unsupported peers can edit and save and receive a specific trigger diagnostic. Keep the existing trigger authority, skipped tick policy and release controls. Clip status reflects the accepted cycle until the next reservation succeeds. Never present an unavailable candidate as sounding.
