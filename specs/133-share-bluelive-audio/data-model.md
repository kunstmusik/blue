# Performance state and ownership

No persisted fields are added. The constraints in bold are normative and repeated in the relevant tasks.

| Record and owner | Fields and relationships | Invariant |
| --- | --- | --- |
| ProjectAudioCoordinator session | documentId, generation, phase, mode, power hold, uses, installed features, diagnostic | **One realtime device owner per project generation.** |
| Main input owner | source kind, sending window, device/channel or editor, owner ID, cancel epoch | **Derive owner from sender and session.** |
| Main prepared batch | request, owner, revision, ordered rows, applied target revision, due sample offsets | **Admit every row together or reject the batch.** |
| Native performance voice | token, resolved target, original fields, exact activation, state, release receipt | **Release the captured activation only.** |
| Main Repeat schedule | armed, interval, tempo, next deadline, pending generation | **Skip missed periods without catch-up.** |
| Evaluation | editor kind, text, request ID, session, result, messages | **Submit original text at most once.** |
| Editor audition | target, edit revision, gesture, sequence, grabbed index or defaults, frozen companion indices, current row, private batch owner | **Only the newest pitch batch may start.** |

## Transitions

1. Project open establishes a fresh generation. Render on Play starts cold. Always On starts preparing. Explicit Power on acquires a hold. Cold → preparing → ready requires a functioning audio path. Expose supported inputs separately from transport status. Pause, Stop and a pending start are distinct states.
2. Power and automatic requests share one preparation. Play and Launch may acquire an automatic use. A ready session accepts inputs. Never claim or auto-start for a renderer gesture. Active uses include scheduled starts, voices through release, armed Repeat, in-flight commands and transport. Release the last automatic use in Render on Play. Never persist or infer the hold from preference alone.
3. Off, device replacement, project switch, host failure or quit increments the generation before awaiting cleanup. Invalidate pending work, release voices, disconnect taps, dispose after outstanding work settles and await device release before replacement. Carry an explicit hold over an intentional same-project device change only. Never carry input, evaluated text or a hold to another project. Failed teardown prevents duplicate acquisition. An explicit start, Audio Off or project change can retry the failed host's device release. Keep automatic warmup blocked until release succeeds. If startup fails after connecting the engine, detach the partial graph and unregister controls once. The coordinator retains a failed close even before graph adoption. A newer document revision or standalone Clip fallback cannot bypass it. Keep prepared Score and Clip media leased until the device closes, then release the leases and finalize any pending capture once.
4. Input created → preparing → reserved → pending → sounding → releasing → retired. Failed preparation retires with no publication. End or cancellation may precede admission or acknowledgement. Remember cancellation through settlement, drop stale starts and release a late admitted token in its original session. Only an exact completion retires a token. A terminal engine failure retires its outstanding uses.
5. An explicit arm starts one Repeat clock. Tempo or interval edits reschedule from the change with the new interval. Take a fresh enabled set at each due tick. Disarm on explicit disable, All Notes Off or teardown. Cancelling the timer drops unsent work. Already sounding cell notes follow their own duration unless explicitly released.
6. Evaluation requested → rejected before send, or sent → submitted, failed or outcome unknown. Preserve late Csound messages in Output. A transient preview transitions from idle to pressed, optionally replaces its pitch batch, then ends exactly once. Each submitted batch has a separate native owner linked to the sending window. Its voices release together without releasing other input from that window.
7. A pitch replacement retains the previous batch owner until release succeeds. Concurrent replacements and End share the in-flight release. After a failure, the next replacement, End or disconnect can release that batch. The installed graph retries failed terminal releases one owner per receipt poll until release succeeds, the voices retire or the graph is disposed.

### Device release and late playback errors

| Current state | Event | Owner and outcome |
| --- | --- | --- |
| Opening or ready | Startup fails, Off or project switch | Shared playback detaches installed observers and requests device closure. |
| Closing | Device close fails | The coordinator retains the close operation and blocks replacement, including a retry for a new revision. |
| Failed close | Explicit retry or project change | The coordinator waits for successful release before starting another host. A failed retry keeps the device and media reserved. |
| Starting, playing or stopping | Start rejects | The playback store reports errors only for the current attempt. Explicit audition cancellation suppresses its late rejection even after a host status update. |

## Persistence and history

BlueData remains authoritative for LiveData, cell identity, sets, roll notes and code. Preserve legacy command text and both booleans under existing load/save rules. No XML writes for arming, panic, Power, evaluation or preview. Keep existing authored Repeat edits on the typed patch path. Turning an already saved-on but disarmed control on is runtime-only. Undo to disabled cancels future ticks. Redo never implicitly arms. Code edits persist independently from Evaluate. Roll commits retain existing Add note and Edit notes history labels.
