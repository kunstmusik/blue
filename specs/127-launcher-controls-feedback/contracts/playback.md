# Standalone control and engine feedback contract

## Workbench commands

Extend the existing typed Clips command union with Track Stop, Stop All Clips and Cancel Track Stop. Each carries document/session identity, expected document revision and the opaque performance handle the view observed. A Track target carries stable group and Track IDs. Cancellation also echoes the observed instance and stop revision. A stale/idle command returns current status or a scoped diagnostic. It cannot open a performance or operate another owner. Keep existing scene/bin operations and transport Stop entry points.

Main registers the targets of launch preparations and queued commands at receipt. Only an admitted later command changes an already accepted performance. A valid stop invalidates older intersecting unpublished starts even when preparation is blocked. A failed launch leaves the previous desired state, including an accepted stop, intact. Releasing an aborted preparation also releases newly acquired media leases. A command already sent to native must resolve against that owner's expected applied revision before the next publication.

Publish a provisional performance handle for pending first-launch preparation. A matching stop can cancel it before any native clock starts. Retire that handle on cancellation or failure. A truly idle view has no handle and cannot start the transport by pressing Stop.

| Request | Native revision and result |
| --- | --- |
| Track Stop or Stop All with a grid | Retain unrelated instances and stop tokens. For every instance affected by this new intent, retain its ID with the new stop revision and captured grid. Adoption cancels a still-queued start and schedules a started one for release. Use the project's actual meter segments for bars. |
| Scoped stop with None | Omit all targeted instances in one publication. This releases at the next available audio block. |
| Cancel Track Stop | Clear only the matching outgoing instance's stop marker. Keep cancelled starts out of the effective set. A completed cursor stays complete even if the request crosses the stop frame. |
| New launch after a stop | Normal admitted launch intent supersedes the targeted pending stop, respecting its own launch grid and release/switch semantics. Preserve all unrelated markers and clocks. |
| Silence or teardown | If all instances complete, keep the established Clips owner and clock. Transport Stop releases them. An idle stop is a no-op. |

A repeated Track Stop keeps the pending boundary for that Track. A new Stop All supersedes individual pending stops so every still-sounding target shares its captured boundary, even after a grid change. Repeating that same Stop All with no change to the covered targets keeps the original tokens and boundary. Main must not use a stale active/queued list to guess whether a just-started instance is safe to omit on a quantized stop.

## Optional engine query

Advertise `runtime-score-clips-feedback-v1` alongside existing Clips v5. Allocate command `0x35` for an owner-scoped enhanced status read using the existing framing, endian order and readiness codes. Keep `0x34`, existing publications and base wire version unchanged. Require the existing Clips and Runtime Score negotiation in addition to the new feature. Use the old status query when the extension is absent.

| Enhanced reply payload, in order | Encoding |
| --- | --- |
| Readiness, owner session/generation, applied revision, observation frame, row count | u8, four little-endian u64, u16 |
| Each row, unique by instance ID | u64 instance, u8 state (1 queued, 2 active), five u64 values for audible revision, phase frames, cycle frames, stop revision and stop frame |
| Unset fields | Queued rows zero all five values. Active rows have positive audible revision and cycle frames. An absent stop has both stop fields zero. |

Reject unknown states, duplicate/zero IDs, a count over 128, an invalid owner/revision combination, phase outside the cycle, inconsistent stop fields and any length other than 35 + 49 × row count. Active audible and stop revisions cannot exceed applied revision. A pending stop carries its absolute output frame. A non-ready reply has no rows. Mirror owner fencing from the existing Clips query. A malformed enhanced response causes stale/unavailable feedback. It must never produce an invented audible transition.

Capture fixed-capacity values in the existing native status exchange on the render path. Read/encode on the control thread. Derive the content stamp from the prepared cycle actually in use. Preserve it on content reuse. The main bridge makes one negotiated foreground query per regular sampling tick with one regular poll in flight. Existing bounded command-confirmation reads are scoped to the same owner. Include advancing observation frames in snapshot publication even when playing IDs are identical.

## Compatibility

| Combination | Expected behavior |
| --- | --- |
| Current app and enhanced engine | Scoped controls, cancel, active/queued membership, source revision, phase and exact stop feedback. |
| Current app and Clips v5 engine | Use the existing full-set stop/cancel mutation, confirmed membership and main's matching stop intent. Show no fabricated phase, waveform head or exact boundary. Explain which feedback needs an engine update. |
| Previous app and enhanced engine | Existing capability negotiation, v5 status bytes, publications and transport behavior remain valid. |
| No compatible Clips engine | Retain offline authoring and eligibility inspection. Keep ordinary Score and Blue Live independent. |
