# Project performance contract

## Negotiation and lifetime

Add independently negotiated `project-input-v1` and `project-evaluate-v1` using the existing versioned capability exchange. Preserve existing commands and startup semantics. Old peers omit the new features. New clients must retain ordinary Score and existing playback capabilities and explain unavailable actions once. No fallback child for Live. A running ordinary engine with an existing safe evaluation path retains evaluation. Never redirect to a different active document or a disk, audition or retiring child.

Use the current command framing and integer conventions. Mirror IDs, types, length checks and rejection fixtures in both codecs. Capture the active engine session and generation before dispatch. Each request includes that fence and a non-reused request ID. Reply with the same identity, disposition and any diagnostic. Validate envelopes, exact lengths, overflow, session and supported feature. Untrusted bytes may not reach the performance thread as pointers. Protocol version and opcodes are allocated together in the source definitions.

## Managed input

- **Batch** carries source owner, cancel epoch, installed revision and ordered rows. Each row has a unique voice token, relative onset, duration or hold, effective instrument identity, audible p-fields including named or fractional identity and typed numeric or string arguments. Derive sample offsets from generated timing at the active rate. Honor the existing engine boundary and event ordering. Never quantize to a Clip beat.
- **Release** names one token or owner. **Panic** cancels all prior managed performance owners in this generation. Neither operates by pitch or instrument number. They cannot cancel a Score event, Clip reservation, monitor or unrelated evaluated code. End is idempotent. Release must still work with a saturated start queue.
- **Receipt** reports rejected, admitted, cancelled, started, released, finished or runtime failure as applicable, including the actual applied frame and token. Distinguish admission from initialization. Never infer completion from history publication. Delayed or duplicate receipts cannot reactivate an expired owner.
- Prepare and reserve batch storage off the audio thread against the installed target map and actual host limits. Recheck owner, generation and applied revision at publication. Publish the entire batch at one block or reject it. Keep delayed starts in an owned, cancellable queue. Preserve shape and capacity errors as scoped diagnostics. Do not take resources reserved for sequenced music. Recycle on exact acknowledgement and terminal cleanup.
- Keep performance voices outside sequenced ownership. Use exact Csound activation handles and applied private voice bindings. Preserve audible p1 and p3 separately from scheduling. Test held MIDI, finite cell timing and early preview end, including instruments reading duration. Retain old definitions through releases. If the installed host cannot express an event faithfully, reject that batch with the exact reason. No silently changed target or blanket instrument turnoff.
- Shared playback uses one installed graph and sample clock. Live-only compatibility uses the same coordinator and normal project device settings. It does not load timeline events. Keep whole-Score fallback available on Play. Never run through a preloaded Score in order to park. An unsupported join reports why and leaves active music alone.

## Direct evaluation

`Evaluate(session, generation, request, orchestra | score, text)` is separate from managed batches and Apply to Audio. Submit even during playback. The sender determines language from the editor. Validate only transport integrity, identity, readiness and representation. Forward Csound text verbatim with no Blue language, routing, target, opcode or scheduling policy. Output is allowed to affect the running music.

Serialize with lifecycle and revision publication at the existing safe Csound boundary. Use the live instance and public compiler or score input. Keep blocking preparation and diagnostics off the audio callback. Do not rerun startup, reset ownership or join a replacement engine. Refresh invalidated channel handles and preserve callback chaining for mixer diagnostics. Fence unrecoverable faults. No promise of glitch-free arbitrary compilation.

Orchestra returns the compiler result. A void score submission reports submitted, with actual Csound diagnostics forwarded to Output. Do not invent success of future events. Deduplicate synchronous messages, preserve later output and distinguish rejection, failure, disconnect and unknown completion. Never resend after timeout. Explicit powered restart uses authored state. No text is written back by evaluation.

On Csound 7.0 an explicit exit can leave the API lock held. Before each synchronous live Orchestra or cold mixer compile, wait for the performer to acknowledge a block boundary. This includes the cold mixer during ordinary Score playback. The compiler runs on its original thread. Keep source preparation and mixer retirement waits outside this pause so cleanup events can advance. Csound 7.1 retains concurrent live compilation.

Ordinary Score input to a running 7.0 cold mixer requires the same block acknowledgement. The lifecycle caller queues the text for Csound to parse on the performer. Startup Score loading stays synchronous. Reject input if the terminal block wins, including the interval before Stop joins the performer. Recheck the instance after joining before restarting or recompiling.

The performer closes mixer and Orchestra publication before waking boundary waiters, then joins the Orchestra worker. A declined compiler call returns `SessionEnded` without spending compiler budget or inspecting Csound registrations. Query retained opcodes only after a recoverable compiler error on a live mixer. Fatal initializers leave destruction to the caller that owns the Csound lock on 7.0.

If Evaluate or a mixer initializer returns a fatal compiler result on 7.0, the calling thread finishes diagnostics, releases the compiler lock, joins the performer without a reset and destroys Csound. Both positive and negative fatal results follow this path. Ordinary compilation errors remain recoverable. If performance itself fails, the performer waits for the lifecycle owner to request the join and destroys its own instance. In both cases detach the Orchestra publication and layout before freeing the host. Preserve terminal status so a late Orchestra query after Stop reports an ended session.

## Probe record for the first playback slice

On macOS, the four isolated project performance probes passed on stock 7.0.0 (67fc4649) and installed 7.1.0 (d0a1283e). The 55 existing compatibility and parity cases passed before changing the host. These are software checks with a null audio driver.

- Before the first performance block, a parked whole Score has consumed no initial events. Advancing this clock to hear a cell also advances authored music. A running stock Score therefore cannot accept managed input. Explicit Power can instead prepare a stopped Live-only host. Ordinary Play keeps the whole Score path.
- Csound resolves named instruments to positive numeric p1. Two overlapping activations can report identical fractional p1 and authored negative p3 independently. Releasing a captured INSTANCEREF starts its tail and leaves its peer sounding.
- Numeric event submission alone does not populate Csound string storage. The public InputMessage path preserved two typed string fields including quotes and backslashes. Keep these generated inputs separate from direct evaluation.
- Reacquire control-channel pointers after orchestra compilation. Chain existing callbacks to collect malformed orchestra and missing score target diagnostics. A void csoundEventString return cannot confirm execution. A separate explicit-exit child returned a nonzero perform result and must be retired.

### Managed input bounds at T031

The native host reserves 128 performance records separately from sequenced Score and Clip records. Reservations include delayed events and remain occupied through release and receipt collection. Admission checks the entire batch and a 16 MiB aggregate pending score-text budget before publication. Capacity failures reject the set without starting a subset.

On the tested SDK, Csound's live score reader has 1,014 usable bytes for string p-fields per event including terminators (SSTRSIZ minus 10). Growing that buffer on stock 7.0 loses string offsets. Reject unrepresentable input, including embedded NUL, CR or LF and a final literal backslash, before dispatch. The byte check applies to the accumulated string fields, not the length of the instrument code or an arbitrary score line. This transport is for structured notes only. Direct evaluation has its own later capability.

## Generated Score boundary

SoundObjects generate before publication. The existing shared protocol receives ordered, finite numeric notes and the original Track or SoundObject ownership. A placement's generated row index identifies the source within a prepared list. Time behavior adds repeat identity. Validate every final onset, duration, target and p-field against the installed program and existing limits. A pickup at a negative local time is allowed only when the final onset is nonnegative. Keep an onset before the render start at its authored beat so ordinary transport entry rules apply.

Run on-load definitions, phrases and enabled JavaScript instruments in the same preparation context. Generate each placement's raw notes and each scripted instrument body once, including any optional Orchestra retry. Each pass processes a fresh copy of the notes and resets its field budget. Dispose of the script context after preparation. Retain the installed revision's raw notes by placement and raw instrument bodies by Arrangement ID or Track ID. A reader extension with missing output must fail without rerunning scripts. A new Score revision prepares its own output.

A queued edit belongs to its original document, revision and audio session. A reader extension also belongs to its initiating seek or Score join. Check those owners after asynchronous work and before preparing media, running generators or submitting a revision. Release unused media when superseded. Once the engine admits a revision, its readers remain available until native retirement even if the initiating request changes.

The engine runs only the resulting events. A compatible preparation does not advance the Score on Power, and restarting transport while powered retains the same session.

### Always-on helpers in shared playback

A fixed instrument layout keeps the compiler's exact numeric or named always-on helper statements in the startup Score. Match each once and exclude the private helper numbers from sequenced and input targets. An authored statement cannot grant itself helper status. If Live Orchestra relocates helpers it removes the original statements and starts the helpers on the first musical activation. Declining that optional relocation alone must leave the Score available for live edits and replay.
