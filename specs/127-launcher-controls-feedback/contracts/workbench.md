# Grid, bin editor and eligibility contracts

## Status and controls

Use the existing Clips status read and push across main, preload and renderer. Subscribe before the initial read, keep the latest projection sequence within the document session, and discard late reads from earlier attach attempts. Bind commands to the performance the user observed. A new window receives the owner's current state, including silence on a running clock.

Provide keyboard-accessible Track Stop in each Track header and Stop All Clips in the grid. Expose Cancel queued stop for the affected Track while it can still apply. Roving focus, clipboard commands, row selection, direct bin Stop and scene actions keep their existing meanings. Use distinct readable or accessible states for a queued start, a sounding instance and a pending stop. A retriggered bin can be both sounding and queued. Announce transitions, never individual progress ticks. Resolve mixed rows from source origin, including Keep Playing across a scene switch.

## Drawing positions

Produce one native observation per owner for all open panels. Consume it through a shared renderer subscription. Interpolate only between fresh observations on the host window's monotonic clock, with one animation callback for visible indicators in that window. Hold at a known stop, next unobserved wrap or one-shot end until a new observation resolves it. Mark timing stale after two regular 250 ms sample periods without a fresh observation. Reject reordered frames/sequences, and stop drawing on hide, teardown or source change. A suspended window waits for a fresh anchor on return. A state or timing update cannot change project content, selection, viewport or history.

Draw the bin editor's playback head separately from its editing cursor. Use the selected bin, sounding revision and verified original media identity. For direct Original, translate output phase using the output and source rates and the reader's source offset. For a bounded prepared cycle, map output frames proportionally into the original rounded source interval. Forward starts at its first frame, reverse at its last frame. For a prepared legacy full-file reader, apply offset and reader wrap/EOF rules in the played file before mapping back to original frames. Hide an invalid, offscreen or silent-EOF position. Source trim alone does not invalidate a verified common recording. For time stretching, the playhead represents nominal position within the source.

## Targeted eligibility read

| Input | Output |
| --- | --- |
| Active document ID, session, revision, scene ID, optional bin ID | Echo identity and target. Return overall result plus reasons tied to project or to stable scene/Track/bin IDs. |
| One bin | Inspect the canonical source and its actual Track assignment. Report passed available checks, a known blocker and remedy, or checks outstanding with a reason. |
| One scene | Inspect occupied bins only, deduplicating per-request media observations. A known blocker takes precedence over unresolved checks. Preserve individual diagnostics. Empty action cells need no source inspection. |

The calling view shows checking immediately. A project revision, media anchor/Save As, relink, relevant selection or manual recheck starts a fresh request. Drop obsolete responses after navigation or close. Main bounds file-header work and observes cancellation between items. Use native paths and existing media roots inside main. Keep source paths and private derivative identities out of renderer diagnostics where the existing media contract uses an opaque identity.

A passing result means the available non-executing checks passed. Explain any specifically deferred dependency. Reading eligibility cannot execute project code, prepare or audition audio, start the engine, change the document, or add a history entry. Normal final admission still validates every target in one scene before publishing it.
