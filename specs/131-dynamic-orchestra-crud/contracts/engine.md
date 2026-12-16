# Live source admission and engine protocol

## Eligibility

Negotiate `live-orchestra-v1` in addition to the existing shared scheduler capability. Advertise readiness per actual startup program. Retain the current v2 envelope, Score, Clips, mixer, channel and generic compile guards. Without the capability or if no safe layout exists, offer ordinary playback and indicate that structural edits need an audio reopen. Try the shared scheduler for eligible untransformed SoundObject layers even when the Track inventory is empty. Fall back to an intact stock Csound Score at startup for unsupported Track-free projects. Blue Live and audition keep their current paths. Do not change project settings or switch hosts to force admission.

Require successful cases for numeric Generic Instruments, a default new source strip, direct output with mixing disabled, and existing compatible Track strips. Use fixed-tempo shared playback with 1–256 outputs (bounded by Csound’s `MAXCHNLS` statistics arrays and the selected device) and stock double-precision Csound 7. Accept a positive integer ksmps when the interleaved block fits the signed 32-bit sample count. Direct voices may use stock device output statements including outc and outch. Mixed voices write a contiguous prefix of the selected bus through blueMixerOut. Require a positive finite project rate that matches the running engine and works with the output device. Keep 44.1 and 48 kHz as the SC-004 performance benchmarks. Let Csound compile and type-check local expressions and statements, including filters, arrays, loops, conditionals and division. Blue checks the single-instrument boundary, host-owned clock and p-fields, dependencies, reserved names and resolved output route. The compiler and native engine share a list of operations that cross these boundaries. This is a compatibility policy for trusted projects, not isolation of arbitrary code. A syntax failure cannot publish a revision. A non-replaceable Generic body may still use shared scheduling after separate checks for instrument references and fixed dependencies. Preserve it in full in the fixed signature.

Named or multi-label definitions, changed globals, UDOs, tables, resources, always-on helpers, self-scheduling, external writers, dynamic target lookup, cross-instrument state, changed bus topology, number-sensitive allocation limits or generated bodies without equivalent proof require reopen. Scan the *whole project* for secondary callers and dependencies on reassigned numbers. Keep existing BSB and BlueX7 value writes working. Unchanged ineligible code can stay only if its independence and timing are proved. Retain existing finite untied event rules for shared playback. Preserve ordinary Csound ties in the unchanged fallback. No general MIDI input expansion.

A checked fixed BSB retains its numeric instrument ID. Its self-event may target only a proven fractional child of that ID. Its generated insert helper is declared in the shared layout and started once with the first musical block. Compiled fixed source and UDO dependencies remain in the signature. A numbered project BSB may use private revisions when its Instrument body passes the Generic voice checks, its substitutions use the existing bindings, it has no always-on helper and its address bank preserves ordering and note precision. Keep the instrument type in the startup signature. A new notes-only Track may target existing instruments while the original reader order and mixer bindings remain fixed. This does not introduce new Track instruments or audio readers.

### Unchanged startup dependencies

Keep project and instrument globals, function tables and UDOs in the ordinary startup program. Admit time-zero numbered Score tables and leave GEN interpretation to Csound. Submit only the expanded voice, using the installed UDO aliases and widget channels. Compare declarations and bindings against startup. Reject edits that need new declarations, alter shared state or redirect host output. Before adoption, check the compiled voice and its resolved UDO calls, including writes through aliased inputs. Keep prior voices active on refusal.

## Build the running projection

1. From the accepted projection plus this intent, produce immutable owner, route and dependency descriptions. Capture owner identity before disabled rows are filtered or temporary instruments numbered. Compare a fixed-program signature covering everything except the explicitly changed eligible descriptions. Never suppress the original signature check on legacy paths.
2. During startup reserve collision-checked numeric positions within stock limits for eligible source versions and new owners. Pin readers, generated Track instruments, helpers, automation and mixer positions. Preserve order of sources, processors and mixer, including floating-point additions, fractional p1 and simultaneous active voices. Check actual allocated addresses before enabling. Active processing order is a separate constraint from dispatch order. If simultaneous versions cannot preserve the required order, reject the edit before publication. Preserve the mixer timing of existing sparse-ID arrangements.
3. Pin each mixer route to its actual bus and channel identity. Test name versus association lookup and Master fallback. For new owners reserve neutral, silent source sites at startup with dry default Master routing, dormant control and meter bindings and a verified summing position. Activate and retire them with the target map. Old notes retain their original path through releases and existing effect tails. Avoid adding any arithmetic to an inactive path that alters the result. A changed send topology, unsupported strip insertion or unavailable ordered position requires a diagnostic. No arbitrary new mixer graph.
4. Store event provenance separately from compiled p-fields. Capture pre-override target, fractional tag, assignability, Track and assignment identity before replacement. Retain explicit note targets and reader addresses. Resolve the current map on each attack, even inside a prepared one-shot or loop. Ordinary Clip content edits keep their existing cycle semantics.
5. On withdrawal, suppress future attacks belonging to that retired incarnation with visible affected-target feedback. No automatic redirection by public ID reuse. Re-enabling the same owner at the same ID restores eligible future attacks. Renumber leaves literal score text untouched. A newly authored or deliberately retargeted event binds against the new map. Revalidate queued groups before launch and cancel the entire group if a required target vanished. A clear revealing an invalid original target, or any edit whose remaining authored program cannot reproduce the proposed result, is deferred as a whole. Preserve the old map until corrected.

## Additive commands

Reserve the following unused command bytes in both protocol registries. Use the existing little-endian bounded codec and response envelope. Validate exact frame length, known tags, UTF-8, finite numbers, field ranges and cross-references before allocating from the session budget. No optional trailing bytes. Test golden vectors across the two implementations.

| Command | Request | Result |
| --- | --- | --- |
| Status `0x50` | Existing shared owner (session ID and generation) | Readiness, reason, applied map, available addresses, route, voice, source-byte, compiler and receipt budgets |
| Prepare `0x51` | Fenced intent, owner deltas, approved source, dependencies, route references and matching event-target changes | Reserved token, pending, ready or typed refusal. No change to new attacks |
| Publish `0x52` | Same fences and ready token | Submitted, then confirmed applied with frame and order after successful processing |
| Cancel `0x53` | Same generation and token | Cancelled before claim or actual outcome after claim |
| Inspect `0x54` | Same generation and token or retained cursor | Pending or terminal receipt, current map, active/draining counts and capacity. Signal a gap explicitly |

Use the existing shared owner pair (sessionId, generation) once per command. Use session-local unsigned 64-bit counter encodings for those fields, request, desired revision, base map, Score and mixer revisions, definition, owner and route tokens. Reserve zero for an absent optional token or initial revision. Frame and within-frame order are zero-based. Main keeps document and history IDs local and maps to opaque tokens. Commands use a version byte of 1, the shared owner pair and the command-specific fields in table order. Prepare and Publish share the same guard tuple (request, desired, base, Score, mixer). Prepare supplies counted owner operations (install, withhold, retarget, clear), referenced schedule revision and event bindings keyed by stable event or Clip instance/event identity. Use unsigned 32-bit length/count prefixes. Carry original numeric fields as binary64. Use the existing bounded shared schedule format for a staged dependent revision. Define the precise field/tag table and freeze cross-language bytes before connecting the handler. Negotiate bounded maxima at startup and reject over-budget lengths before copying. Include a supported profile permitting 100 sequential edits with reclaimed addresses.

Distinguish pending, ready, submitted, applied, unchanged, cancelled, superseded, stale, invalid, unsupported, capacity, compile failure, preparation failure, session ended, fault and evidence gap. Bind retries to identical content. Never retry admission blindly after a lost response. Inspect the token and actual applied map. If history has expired, resynchronize and never report an unverified success. Keep diagnostics bounded and retain full compiler detail in the existing Output path.

## Performance and cleanup

- Main serializes intent ordering alongside Score and mixer revisions. Prepare outside history and IPC critical sections. A control worker serializes stock compiler access with cold mixer preparation, without blocking Stop or Cancel. Count compiler attempts and bytes even on failure. Validate readiness, absence of public side effects and actual stock lock/merge behavior. No raw public redefinition, compilation, allocation, file access, blocking locks or destruction in Blue's performance callback.
- When a private bank wraps, the compiler can reserve an inactive lower address while higher voices drain. Exclude leased, active, rollback and quarantined slots. The performer checks ordering and revision fences each block and keeps the same submission for up to 250 ms of audio from the first blocked frame. A continuing conflict returns the existing stale lease diagnostic. Cancel and Stop can prevent adoption through the order check. The performer releases a cancelled slot once it finishes reading the candidate. Only a confirmed claim changes dispatch or counts as a changing block.
- Before a block, recheck owner, device generation, current desire and applied bases. Resolve conflicts with a competing mixer or Score publication by rejecting the stale base and preparing again. A single claim adopts the target map, dependent route/binding changes and staged schedule together, or none. No dependent revision can be adopted by the usual standalone publication path first. Apply transport invalidation before accepting stale work. Resolve due source commands against the new map, then order releases and starts per the shared contract. Record the effective frame and order after the successful block. Silent parked or paused adoption must not advance the musical playhead.
- Preserve shared arm, activation and receipt checks. Dispatch to the private address, expose authored p1, p2, p3 and remaining fields in the body, preserve stock scheduling fields and verify release identity at deinit. Release by captured activation and generation only. Maintain allocation suppression semantics. An invalid proposal or safely detectable initialization failure keeps the old version. A real fault in an already performing note follows the existing host-fault path, never a fabricated successful rollback.
- Control reclaims a retired slot after the last pending dispatch, reader, route, binding, release and deinit reference and a completed block fence. Track compiled template memory separately. Prevent unbounded growth, retain the accepted map on exhaustion and report the limiting resource. Cancel or drain workers and join outside the callback before destroying Csound. Invalidate all tokens on generation change.

## Version 1 body replacement layout (US1)

The body-only operation is a single install at an existing immutable target and route. No event or schedule changes are permitted in this increment. A second record or trailing operation is invalid. Reserve extensions for later structural changes under separate negotiation. Startup markers define the ordered address set. Main retains the mapping from each initial logical number to its document identity.

All integers unsigned little endian. The command byte is outside the payload. The common prefix is version u8=1, sessionId u64, generation u64. Both owner fields are nonzero.

- Status has only the prefix. All other commands append requestId, desiredRevision, baseRevision, scoreRevision and mixerRevision, each u64. Require requestId and scoreRevision nonzero and desiredRevision greater than baseRevision. Zero mixerRevision means the initial or absent mixer.
- Prepare additionally appends ownerKey, definition and route (u64), target and byte length (u32), then the expanded UTF-8 body. Require target 1..32767, ownerKey and route equal to the pinned target and definition nonzero. No NUL or malformed UTF-8. Require a nonempty body after comment removal and routing expansion. Refuse wire payloads larger than the entire 16 MiB source budget. Before compilation, charge the actual source plus generated wrapper to the remaining session budget. Do not cap individual statement lengths or the original editor text.
- Reply repeats the prefix, followed by requestId (0 for Status), appliedRevision, frame, scoreRevision and mixerRevision (u64), then order, active, draining, available, programs and sourceBytes (u32), outcome (u8), detail length (u32) and UTF-8 detail up to 1024 bytes. Programs and cumulative source bytes are capped at 1024 and 16 MiB respectively. Retain up to 128 terminal receipts with at most 16 MiB of source bodies in total. Evict oldest first. A retry or inspection of an evicted request returns a gap without recompiling. The applied revision pins the known owner map for US1. An unknown revision must never be inferred as success.
- Outcome tags in order from 0 are pending, ready, submitted, applied, unchanged, cancelled, superseded, stale, invalid, unsupported, capacity, compile-failure, preparation-failure, session-ended, fault and gap. Frame and order are meaningful for applied results only. Successful adoption advances the applied counter by exactly one from the submitted base. The desired revision and request token may have gaps after failures.

Golden vectors in `native/blue-engine/tests/fixtures/orchestra-revisions/v1.json` exclude the outer command byte.

## Structural prepare and Track playback

The `live-orchestra-structural-v1` capability adds a version 2 Prepare request
over command `0x51`. Publish, Cancel, Inspect and ordinary receipts retain the
version 1 encoding. The common owner and revision fence fields are unchanged.
After the fence, encode an operation count u8 of 1 or 2. Each operation starts
with a tag u8, target u32 and nonzero owner key u64. Tag 1 withdraws this owner.
Tag 0 installs a source and adds the expected previous owner u64, nonzero
definition u64, reserved route u64, source length u32 and the exact UTF-8 source.
Zero expected owner means the site must be vacant. A two-operation request
withdraws the same owner before installing it in a different vacant site.
The performer validates both operations before switching either mapping.

The startup declaration `;@blue-live-orchestra-cold` uses the same four numeric
fields as a source declaration. It identifies an inactive source bank with its
own physical definition slots and a fixed route. The mixer declaration can
include its public position after its physical address. A cold site's first
owner can claim its public label as the bootstrap key. A later owner has an
independent key. A prepared note records its owner key. The performer suppresses
attacks from retired owners and rejects a pending launch group whose Clip bindings
no longer match. Previously sounding activations retain their physical source and
route until release acknowledges deinitialization.

A negotiated shared Score publication can append a Track metadata section after
the existing reader rows. Its fields are version u8 of 1, reserved site count u16
and that many pairs of Track key u32 and public target u32. The section ends with
an event count u16 and records of Clip instance ID u64 (zero for Score), event
key u64, original p1 f64 and assignable flag u8. Original p1 zero indicates an
unresolved numeric fallback. Track sites stay pinned to their startup identity.
At onset a mapped assignable event uses its active Track target or the original
owner binding with its full fractional p1. A withdrawal that would reveal an
unresolved target in the current Score or a retained Clip is refused. Explicit
notes, Score automation and prepared audio readers keep their own dispatch paths.

## Initialization rollback status

A version 2 Status request adds a u64 initialization failure cursor after the
shared owner pair. The corresponding version 2 receipt appends a presence byte
after the existing diagnostic. If present, the next record contains sequence,
failed request ID and block frame as u64, then target u32. The first sequence is
1. Records remain indexed for the session and are bounded by its compiler budget.

An isolated failed note initialization can restore the immediately previous
body when the installed owner and route are unchanged and the previous physical
address still preserves the order of surviving voices. The previous address
stays reserved until another change replaces its recovery role or the session
ends. When the fault occurs after a confirmed edit, rollback advances the
native map revision. Failure in the claim's own block refuses the edit without
advancing its revision. Scheduling resumes with the restored source on future
onsets. The failed attacks cannot be recovered inside an already rendered
block, so a capture containing a failure is excluded from exact performed
render comparisons. An unrelated Csound error, a structural owner change
or a definition that cannot be restored safely retains the host fault behavior.
