# Shared engine protocol

## Negotiation and payloads

Use the existing protocol v2 envelope. Add the independently advertised feature `runtime-score-shared-v1`. Require its session readiness for the actually compiled orchestra, device, runtime ABI and settings. Keep the legacy Score v6, Clips v5 and feedback v1 opcodes and encodings intact. Missing support, incompatible runtime, unsupported program, unavailable device and profile mismatch produce distinct results. A build version or two existing capabilities cannot substitute for shared readiness.

Use the project's positive finite sample rate, positive integer `ksmps` and
output count when supported by the running device and engine. Stock Csound 7
uses fixed statistics arrays for 1–256 outputs. Require `ksmps * nchnls` to
fit a signed 32-bit sample count. The standalone launcher shares these layout
checks. Preserve [component-specific requirements](../../../docs/blue-engine.md#sample-rates-and-routing)
for prepared audio, panning and effects. Check [live replacement eligibility](../../131-dynamic-orchestra-crud/contracts/engine.md)
separately from scheduling.

Track-free projects using the full Csound Score also require `runtime-score-shared-stock-v1`. Their generated
orchestra declares `;@blue-score-shared-stock-v1`, and the original score text
remains in the CSD. The empty Shared event revision carries the transport clock
and ownership. Csound schedules the embedded events and determines completion.
The parked and paused native states do not consume a Csound block. After Stop
or completion the project audio coordinator retires that performer and prepares
another when the lifetime calls for it. Live mixer processing uses the same
Csound instance throughout an active run. The tracked control behavior below
applies to the scheduler that can switch individual Track sources.

| New command | Request and response contract |
| --- | --- |
| Shared publish, `0x36` | Publish a complete immutable Score/Clip/Track revision with session and generation, expected applied revision, original event fields, source ownership, ranges, tempo/meter grid, channel automation, target bindings and available reader entries. Validate while the last accepted revision plays. |
| Shared control, `0x37` | Submit a uniquely identified transport, source-change group or cancellation for an owner, observed transport-run token and admission revision. For a rolling clock, reserve the intended crossing before asynchronous preparation, then mark that reservation ready. Return admission, rejection or retained result. A source change addresses one or more Track keys and a desired source, grid and entry choice. Cancel identifies the original command and still-pending members. |
| Shared read, `0x38` | Read readiness, negotiated limits and one consistent snapshot of owner, revision, stream frame, transport-run token, beat/pass, Score participation, per-Track current and pending sources, and retained results. Expose bounded ordered applied records to the verification consumer with an explicit overflow result. |

Extend TypeScript and native codecs together. Use the existing little-endian integer, float and length conventions. A new schema fixture defines valid byte examples and rejected boundaries for all three commands before either side dispatches them. Base envelope, legacy byte fixtures and old-engine fallback remain regression cases. Preserve frame/ID precision with native unsigned 64-bit and TypeScript bigint inside the engine client. Across renderer IPC use validated lossless decimal strings for these values. Session Track keys join to durable project IDs in main. Never infer a Track from its name, instrument index, channel or scene column.

With `runtime-score-shared-clear-end-v1`, a Seek can append one byte `0x01`
after the position beat to clear the range end installed by Play. Stage both
changes on the same transport clock and apply them together only on success.
An ordinary Seek omits the byte and preserves the range. Reject other flags,
extra bytes and a reused command ID with a different range policy. A ruler
click that clears a bounded run requires this capability. An older peer
keeps the current performance and receives no extended packet.

When the engine advertises `runtime-score-shared-clip-phase-v1`, a Shared read
may append byte `0x01` to its existing payload to request clip phase. After each
Track's pending source fields, the reply then includes a presence byte and, when
present, two little-endian binary64 frame distances for the clip's current phase
and cycle length. The values come from the sounding cursor in the same
post-perform snapshot. Pause holds that cursor and a loop edit changes its
reported cycle length when the edit takes effect. Reads without the request byte
retain the original reply layout.

Shared read reports `host-fault` readiness for a permanently failed native owner. Its `frame` is the first failed control block, even if the host advances or closes before the next read. The terminal snapshot retains available command results and applied records. The terminal readiness and frame remain authoritative when no command was pending or retained evidence overflowed. A healthy musical Stop or natural Score ending can park a ready host. Main retires a failed owner's audio generation, shows the fault frame and recovery action, and waits for device release before admitting a fresh Play or Audio On.

Reuse the current negotiated candidate, event, voice, result and command limits. Count Score plus Clips contributions together, including near-simultaneous releases that still occupy slots. A caller can discover limits through Shared read. Invalid values, unknown tags, duplicate targets, oversized messages, trailing bytes, stale owners/revisions and missing bindings fail without replacing the active graph. Assign a new transport-run token on start and invalidate it on retirement even if the warm audio generation and document revision remain identical. Starting from rest validates the last observed parked token and returns the new run. A late command, ready signal or cancel for a prior run is stale. Idempotent retry of the same command/payload returns the retained result. Conflicting reuse is rejected. Following expiration or feedback loss, rehydrate from the authoritative snapshot and mark an incomplete evidence run inconclusive.

The shared candidate embeds the legacy body behind a 32-bit byte count. It appends the positive
Track inventory, each Score row's Track key and authored ordinal, and the prepared reader spans.
A zero Score owner is unscoped. Reader entries identify the event within Score or a Clip
instance and express the half-open span and prepared entry in rendered output frames. The
request and reply bytes are exercised by the TypeScript and C++ suites.
[Shared fixture](../../../native/blue-engine/tests/fixtures/shared-playback-wire.tsv)

Score rows that use the same prepared asset share a media ID and generation while keeping
separate event keys and playback cursors. Private worker output is immutable while leased.
Main fingerprints original audio during Score preparation so an in-place sample edit creates a
new generation, even when the file length and modification time are unchanged. An unrelated
Clip publication reuses the prepared Score binding and its existing native PCM.

Prepare Track audio that intersects the selected Score window. Event-mode mute and solo
exclude Track events before media preflight. Audio-mode mixer gates leave those events in
the schedule so the mixer can unmute a reader at its current phase. Keep the full reader
interval for a clip that intersects the window. Where an explicit Seek reaches before the
prepared start, the shared owner widens the reader window before moving the cursor.
A Clips-first join uses the current position and leaves the upper end open because
Clips already owns the running transport. The shared owner waits for the newly
required readers before joining Score. If a recording is missing, the previous
schedule and source stay active. Competing seeks,
document edits, Stop and host replacement invalidate the superseded request.

A quantized or asynchronous reserve returns the crossing captured from the latest audio
snapshot. The caller can mark a reservation prepared when the admitted revision already has
the requested bindings. A prepared immediate request without an explicit crossing takes the
first boundary that consumes it and reports that frame after the block. Async work uses a
separate Ready referencing the original command. The read snapshot includes the greatest
observed command ID, retained results, and an ordered verification cursor. An overflow means
the requested evidence window is incomplete.

The generated shared orchestra declares the instrument IDs that require prepared readers.
Each event targeting one must supply a reader descriptor and an absolute media binding.
Candidate publication decodes mono or stereo media through the Csound soundfile SDK into
immutable native-rate float64 buffers within a 256 MiB per-session sample budget. The control
thread validates the authored cursor and the full eligible entry interval before admission.
Each activation owns its cursor. The control thread retains storage through the Csound release
acknowledgment and reclaims it afterward.

The control thread compares four cubic evaluation modes with exact stock `diskin2`
output over a deterministic stereo fixture. No unique match, an invalid cursor, and unsupported,
unreadable, non-finite or over-budget media reject the shared publication without replacing
its sounding sources.

A rejected publication can append a precise reader issue with its Track key, event
key, and optional Clip instance. The app resolves those keys to the authored labels
and gives recovery guidance.

The shared reader instrument contains no disk-opening path. Ordinary
Disk and legacy playback retain stock streaming. The standalone native comparison covers 32,
44.1 and 48 kHz source rates, fresh fractional entries including negative offsets, full-file
wrap, and non-wrapping end padding.
[Stock reader timing and interpolation](https://github.com/csound/csound/blob/1a2665f95a96996a24049d18a6bc7e8a24914693/OOps/diskin2.c#L1221-L1288)

Scoped Stop All Clips resolves its membership on the performance thread. It removes pending
Clip starts and schedules stops for the currently Clip-owned Tracks together. A Track following
Score retains that source when its pending override is removed. Direct Clip Stop supplies the
expected Track and Clip instance and reports a stale source if its applied ownership has changed.

Shared snapshots can append a retirement fence and ordered unique Clip instance/media revision
pairs. The fence names the last command consumed at the captured block. Ownership includes
pending instances, the playing and next published loop bindings, and every activation still held
through its release acknowledgment. A zero media revision identifies synth-only or not-yet-published
media. Keep private submissions alive until their fence, and use the retained pairs independently
of applied-record overflow. A further optional tail carries Score reader media identity and
revision pairs. Native reports the backing PCM while a prepared revision or an
actual activation owns it. Main can retire an older Score media lease after
the reader disappears and the covering publication is confirmed.

The IPC control thread stages immutable revisions and queues requests. The performance thread
owns the transport, active Track sources, native activation handles, and pending reservations. It
publishes one snapshot after the block and host receipts complete. A failed preflight leaves the
previous sources intact. Transport Stop parks the host and retires the run. Teardown joins the
performance thread before reclaiming the session and its published revision data.

## One audio boundary

1. Resolve an explicit terminal action or seek first. Audio Off/Transport Stop cancels outstanding groups. An explicit Seek cancels pending changes before dispatch at the new beat. At a normal loop crossing, map the incoming beat and preserve already running Clip phase. Apply a due group at that crossing before dispatch of incoming Score events.
2. On a rolling transport, reserve the command’s intended pass/beat and corresponding frame before media work. A supplied crossing that is already closed returns a missed result. With no specific crossing requested, disclose the earliest eligible crossing at admission. From rest the first launch establishes its own origin after preparation. At the reserved crossing use the latest applied Score content for a Return, revalidate prepared bindings after an intervening edit/Undo and reject the whole surviving group if it cannot meet that frame. Validate the entire surviving group and the combined budget before committing. Check qualified content, prepared media, held releases, command fencing and native voice capacity. Keep prior sources on rejection. Never do compilation, file searches, memory allocation or unbounded logging in the callback.
3. Select outgoing voices by their actual activation and source. Suppress outgoing boundary onsets. Apply owned releases and the new sources, then emit due incoming onsets once in reference-compatible order. Do not restart the mixer or release other Tracks that share an instrument number. Update project automation from the current Score position in its established processing order.
4. Confirm the effective result only after the Csound block and any expected activation receipts. A switch with no incoming onset can still be effective. Retain frame, within-frame ordering, revisions, entry positions, releases, target membership and any reason. Preflight failure preserves the previous source. An unexpected post-commit host fault ends the affected performance with a diagnostic and enables a fresh recovery.

The host is the original full qualifying orchestra. Preserve authored p-fields, numeric execution order, Score-only layers and source/mixer state. Do not reserve a fractional instrument number that can collide with a user instrument or release notes by instrument number. Map each musical grid crossing to the same sample block as its stock file-score downbeat, including stock tie behavior. For a switch at frame F, outgoing onsets occupy frames less than F and incoming onsets occupy frames at or after F. All authored onsets rounded onto F belong under the new source, even when their nominal beats straddle the grid. Regular note and tail ordering within the block follows the reference. Select only still-open boundaries. A late new request is offered the next crossing at admission, and an already accepted request that misses its boundary fails visibly. Immediate and None use the first unprocessed block. Enforce the same rules after a mapped loop crossing. For warm uptime, anchor time-dependent authored values to the performed reference or decline the program before sharing.

The nearest-period rule and numeric-note ordering are based on observed behavior in
Csound 7.0.0. Blue implements the matching arithmetic and tie comparison in its own code.
[Stock control-period calculation](https://github.com/csound/csound/blob/c58f4de6b8056b9356f31615b395b3bfd9bd0775/Engine/musmon.c#L1464-L1475)
[Stock note ordering](https://github.com/csound/csound/blob/c58f4de6b8056b9356f31615b395b3bfd9bd0775/Engine/sort.c#L58-L87)

The shared scheduler measures audible p2 from the start of the musical run. The original instrument
receives the warped duration as p3. Csound schedules the release at the rounded nominal endpoint,
including when the onset rounded differently. The parked audio prefix leaves these audible fields
unchanged. At natural completion the mixer keeps running through its configured tail.
Pause freezes the shared Score and Clip clocks and releases their sequenced voices while the
mixer continues. Resume preserves each Clip's cycle position. It enters a spanning supported audio
reader at the retained frame and waits for the next onset for ordinary instrument notes.
The compiled orchestra identifies its unscoped automation helpers so their final onsets can
run at the rounded end of a bounded Score. The selected range's end remains exclusive
for ordinary notes.
[Stock tempo warp](https://github.com/csound/csound/blob/c58f4de6b8056b9356f31615b395b3bfd9bd0775/Engine/twarp.c#L57-L76)
[Stock note expiry](https://github.com/csound/csound/blob/c58f4de6b8056b9356f31615b395b3bfd9bd0775/Engine/insert.c#L1484-L1495)

[Validation rules](../data-model.md#validation-rules) · [Replay and device evidence](parity.md)
