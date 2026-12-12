# Instrument ownership and lifecycle

All new state is transient. Only ordinary project instruments, references and mixer associations are saved. No XML, settings, clipboard or library extensions.

## Entities and invariants

| Entity | Owner and fields | Required constraint |
| --- | --- | --- |
| Instrument owner | Main. Document identity plus assignment history node or group and Track ID with creation identity. Links current public label, enabled flag, authored definition and accepted definition. | A duplicate or recreated owner always gets a fresh key. |
| Definition | Main freezes exact source, public ID, dependency and route fingerprints, target kind and an independent version. Native owns prepared instructions. | One version denotes one immutable body and binding set. |
| Target map | Native. Session, applied revision, public target → owner → definition, private dispatch address and mixer lease. | Each enabled address resolves to exactly one eligible owner. |
| Attack | Data supplies event identity, Track, original p-fields, assignability and intended owner. Native resolves it at onset. | Keep original p1 and explicit versus assignable targeting. |
| Request | Main and engine. Document, generation, base, token, desired state, changed owners, expected schedule and mixer revisions. | A token may repeat only with identical bytes in its generation. |
| Voice lease | Native. Activation handle, slot generation, version, route, control bindings and release state. | Reuse only after the final activation and all dependent references retire. |
| Audio history edge | Main. History entry ID, before/after state IDs and per-owner previous/accepted audio endpoints, scoped to the audio generation. | Only confirmed changes create audible history edges. |
| Receipt | Native. Outcome, token, revision, frame, order, diagnostic and resource usage. Main publishes a serializable projection. | Frame zero is valid. Applied revisions increase independently of document revisions. |

The [engine contract](contracts/engine.md) owns the wire encodings, field limits and command outcome sets. The [editor contract](contracts/editors.md) owns display states, labels and gesture semantics.

## Valid transitions

1. **Project.** Fresh audio seeds accepted state from the authored snapshot after successful startup. New text changes the authored endpoint only. Other document edits compile against a detached overlay of accepted instruments and bindings. No speculative definition enters the active map.
2. **Request.** Desired → preparing → ready → submitted → applied. Rejection, cancellation, capacity or a stale base ends an unadopted attempt. A lost response enters inspection. Cancel races resolve against actual native adoption. Main never releases a prepared lease merely because a caller timed out.
3. **Version.** Reserved → compiled privately → eligible → active → draining → reclaimable. An unused prepared version skips activation. An old definition can have zero new targets and many sounding voices. Its lease includes its prior route until all references drain. Recheck generation on reuse. Count compiler storage separately from live voices.
4. **Voice.** Scheduled events have no activation. An accepted onset acquires one version. Successful initialization gives an active voice, then release and final deinitialization. Stock suppression creates no lasting activation. A real performance fault ends the session with its original diagnosis.
5. **History.** Capture history transitions before asynchronous preparation. Preserve immutable audio endpoints for retained edges, subject to the history memory budget. Prune on branch truncation, eviction and teardown. Keep the current accepted sound independently. Reprepare a retired endpoint on Undo. A failed restoration leaves the project at its restored endpoint with a visible sound difference.
6. **Session.** A paused or parked supported host can prepare and adopt without advancing musical time. Transport Stop cancels pending run work. Always On retains accepted state if the host survives. Audio Off, project replacement, host loss or dependency-changing Save As fences requests and retires the entire generation. Retain only an error summary for the current document. A fresh open starts from the project.
