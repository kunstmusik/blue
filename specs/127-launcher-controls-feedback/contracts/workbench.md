# Grid, bin editor and eligibility contracts

## Status and controls

Use the existing Clips status read and push across main, preload and renderer. Subscribe before the initial read, keep the latest projection sequence within the document session, and discard late reads from earlier attach attempts. Bind commands to the performance the user observed. A new window receives the owner's current state, including silence on a running clock.

Provide keyboard-accessible Track Stop in each Track header and Stop All Clips in the grid. Expose Cancel queued stop for the affected Track while it can still apply. Roving focus, clipboard commands, row selection, direct bin Stop and scene actions keep their existing meanings. Use distinct readable or accessible states for a queued start, a sounding instance and a pending stop. A retriggered bin can be both sounding and queued. Announce transitions, never individual progress ticks. Resolve mixed rows from source origin, including Keep Playing across a scene switch.

## Drawing positions

Produce one native observation per owner for all open panels. Consume it through a shared renderer subscription. Interpolate only between fresh observations on the host window's monotonic clock, with one animation callback for visible indicators in that window. Hold at a known stop, next unobserved wrap or one-shot end until a new observation resolves it. Mark timing stale after two regular 250 ms sample periods without a fresh observation. Reject reordered frames/sequences, and stop drawing on hide, teardown or source change. A suspended window waits for a fresh anchor on return. A state or timing update cannot change project content, selection, viewport or history.

Temporarily missing timing leaves a muted bar at the last confirmed position when available. Clip state, focus and layout stay stable. **Check Playback** explains unavailable position feedback on request. Announcements still identify the sounding and queued sources and pending stops.

Draw the bin editor's playback head separately from its editing cursor. Use the selected bin, sounding revision and verified original media identity. For direct Original, translate output phase using the output and source rates and the reader's source offset. For a bounded prepared cycle, map output frames proportionally into the original rounded source interval. Forward starts at its first frame, reverse at its last frame. For a prepared legacy full-file reader, apply offset and reader wrap/EOF rules in the played file before mapping back to original frames. Hide an invalid, offscreen or silent-EOF position. Source trim alone does not invalidate a verified common recording. For time stretching, the playhead represents nominal position within the source.

## Targeted eligibility read

| Input | Output |
| --- | --- |
| Active document ID, session, revision, scene ID, optional bin ID | Echo identity and target. Return overall result plus reasons tied to project or to stable scene/Track/bin IDs. |
| One bin | Inspect the canonical source and its actual Track assignment. In a direct PianoRoll or a linked Instance, a numeric instrument such as `1.125` identifies instrument 1 and preserves the fractional note tag on launch. Report passed available checks, a known blocker and remedy, or checks outstanding with a reason. |
| One scene | Inspect occupied bins only, deduplicating per-request media observations. A known blocker takes precedence over unresolved checks. Preserve individual diagnostics. Empty action cells need no source inspection. |

The standalone bin and scene menus offer **Check Playback**. Only that explicit command starts a request. The calling view opens **Output → Project Messages** with the result or read error. Opening, selecting and editing launch neither a check nor a visual or spoken preflight announcement. A new check supersedes the preceding request from that view. Drop unfinished results after navigation, close, a document or media-anchor change, or a transition to shared playback. Main bounds file-header work and observes cancellation between items. Use native paths and existing media roots inside main. Keep source paths and private derivative identities out of renderer diagnostics where the existing media contract uses an opaque identity.

A passing result means the available non-executing checks passed. Explain any specifically deferred dependency. Reading eligibility cannot execute project code, prepare or audition audio, start the engine, change the document, or add a history entry. Normal final admission still validates every target in one scene before publishing it.

Use the streaming reader’s layout check for ordinary full recordings. Bounded excerpts and prepared readers require verification of the sample layout. When selected bins resolve to the same file, inspect it once at the strongest level needed by those bins. Recording reasons and remedies use the stable bin and Track address and describe the problem without embedding recording paths or private derivative identities.

## Ownership at asynchronous boundaries

| Owner | Start and completion | Cancellation or supersession |
| --- | --- | --- |
| Main Clips command queue | Admits scoped stops against the current document revision and performance, then holds the grid label and meter segments through publication. The provisional handle authorizes independent launches already received while the first preparation is pending. | Intersecting unpublished work releases its preparation leases. A bin action covers its own bin, including an unpublished scene containing it. A retired handle cannot admit further commands. Transport Stop invalidates the queue generation. |
| Workbench grid instance | Captures the document session, performance, host window, and scene, Track or bin address at the gesture. After pending slot edits settle, it supplies the latest revision if those identities still match. | Project or performance changes, a missing target, host moves and close discard deferred work. A submitted failure is displayed only while its project revision and view still match. |
| Native observation and host window clock | Main publishes the original observation against the monotonic time origin. Each host computes its phase from that timestamp. A repeated render frame can update status without refreshing timing. | A hidden window stops drawing. On return, it waits for an observation newer than its resume time. The renderer expires timing at 500 ms from observation even when the initial read arrived late. |
| Eligibility view and main request lease | The explicitly checking view holds its own request ID. Main owns the request by sender and ID and checks the captured media anchor after each header read and at completion. | Navigation, a project or path change, and host close cancel that ID. Destroying the sender cancels all of its reads. Only the matching view accepts a settled reply. |
