# Selection, Machine and execution contract

Applies to FR-002, FR-008–019. Preserve [ordinary generation](../../119-machine-consolidation/contracts/generation.md) and [XML acceptance](../../119-machine-consolidation/contracts/machine-xml.md).

## Projection and timing

Build a selection projection with source-to-copy identities. Resolve nested PolyObjects and Track children by path, collapse descendants of selected ancestors, reject ambiguous or missing references and guard reference cycles. Keep original sibling extents for scale, repeat and normalization without evaluating unselected code. Clear only layer mute and solo on retained paths. Keep object mute semantics, mixer topology and Track bindings by stable ID. Select required media and private resources only. Follow the ordinary selected render window, including leading silence, clipped repetitions and overhang. Split the musical end from the mixer extra time.

For a tempo map with elapsed seconds T at absolute beat b, onset in the audition is T(b) − T(origin). Derive each duration by subtracting mapped endpoints. Use the same map for pickup/crop, automation, media offsets and clock display. Convert endpoints to the session frame grid once. Preserve local elapsed phase at entry. A silent selection with valid geometry completes normally. Never count the mixer tail twice. Ordinary shared Score and Clip clock qualification stays intact.

## Machine lowering

| Mode | Active work | Output |
| --- | --- | --- |
| SCORE | Parse note text or run the chosen script and source processors once | Ordinary events only. Reject unresolved self intent. Never install retained private resources. |
| AUDIO | Follow existing Sound duration and window rules, including outer processing | One automatic private note per surviving use. Ignore retained generator, its runtime and its local processor chain. |
| BOTH | Generate once, tag explicit `<MACHINE_ID>` p1 using the existing signed/fractional grammar before numeric processing | Zero or more ordinary and self events. Only surviving self groups require definitions. Never synthesize another note. |

1. Walk placements, nested Instances and repeated structures. Analyze active paths without executing generators. Normalize each source once per requested evaluation using the original script context and order. Preserve on-load definitions and scripted instrument dependencies. Use existing note text diagnostics and script compatibility. Keep event lineage through native and Java processor reconstruction.
2. Carry self intent alongside temporary p1. Remap surrogates when reusing a batch in another compile context. A numeric collision is ordinary. A processor replacing an integral target clears self and preserves its explicit target. Ordinary assignable events follow normal Track rules. Apply local processors, time behavior, outer transforms and final range in existing order. Validate resulting intervals, targets and typed fields against the receiving surface. Existing shared Score limits on numeric finite schedulable events still apply.
3. Fork occurrence identities per repeat and Instance. Audio follows the transformed note. Both uses the declared duration for NONE and the processed source span including leading silence for scaled or repeated output. Transform full origin and span together, normalize with the Instance, clip surviving notes and hold endpoints for tails. Retain one curve phase across self notes. Allocate only after outer processing and range selection. Keep ordinary CSD finalization unchanged.
4. Emit ordered events, explicit destination kind, occurrence descriptors, immutable dependency signatures, channel bindings, media and per-owner diagnostics. Separate mutable private resources from the fixed startup signature. Resolve against installed routing and accepted definition versions. No private ID or transient path enters XML.

## Execution and cache

Electron main supplies existing QuickJS, Java Python/Clojure and external command services under the normal project permissions, working directory, cancellation and timeout rules. Do not execute active scripts during pure qualification, on editor hover or through an implicit fallback. Keep slow execution off UI/audio threads, close isolated sessions on all paths, abort child work where supported and discard late results otherwise. Source execution errors retain owning object, language and line where available.

Cache raw immutable results by detached revision and placement, path and evaluation context. Clone before processing. Retry, seek, reader extension and ordinary loop traversal within an accepted revision reuse the original evaluation. Never share mutable compile state or reuse across a new trigger. New accepted Live triggers evaluate afresh. Clip cycles reuse the launched plan until a successful cycle refresh. Reinitialize occurrence timing per pass. Preserve empty results distinctly from failed preparation.

## Compatibility

Keep existing loader and writer rules for known versions and maintained aliases. Permit valid private Machine modes nested in Live as an explicit expansion of placement eligibility. Validate contents first, including inactive members. Preserve library reference normalization and shared resource dispatch. Conflicting representations, unknown members and malformed enums retain a diagnostic with source, owner/path, member, value, severity and recovery. No partial publish, stripping, arbitrary XML storage or silent Java export downgrade. No new migrations.

## Machine function tables

Only a surviving self-directed event can request its canonical owner's bank. Expand widgets first. Accept at most 64 standalone `giName ftgen 0, 0, size, gen, ...` statements per bank. Keep declaration order, normalize comments and continuations outside strings, and substitute owner-local identifiers consistently in declarations and reads, including suffixes containing `<INSTR_ID>` and `<INSTR_NAME>`. Machine namespaces are reserved. Numeric GEN arguments must be finite literals. Accept either sign of GEN 1, 2, 5, 7, 9, 10, 20, 21 and 24. GEN24 references an earlier table of the same bank. Absolute literal size is at most 1,048,576, with zero reserved for file-backed GEN01. GEN01 takes a literal file, nonnegative offset, format and channel. For deferred header-based loads with a known WAV or AIFF frame count, compare skip frames at the source rate. Leave unresolved formats and paths to Csound.

Inside a voice, lower standalone i-rate `ftgen` or `ftgentmp` with zero number and time to a fresh temporary allocation. Require a positive literal size up to 1,048,576 and at most eight tables per voice. Allow the startup generators except GEN01 and GEN21. Initialization may use local inputs, including a GEN24 rescale of an immutable bank. Accept `tableiw value, index, handle` with a direct owned handle and an integer literal index from zero through size minus one. Reject aliases as destinations, reassignment, unsafe control flow and writes to shared tables. The native proof is authoritative.

Use the installed inventory even for subsets. Adding a bank or changing its fixed dependencies requires a fresh session containing that owner. Clip and Live triggers can reuse a linked owner's bank. They never run dormant startup code speculatively. A Machine used only by a Clip or Live trigger needs an installed owner before it can use fixed tables. Per-note tables need no bank.

### File selector changes during shared playback

A stable, literal BSB file selector may replace the entire filename operand of a deferred-size, header-based GEN01 with unchanged arguments. Reject startup dependencies on the changed sample. Keep the installed startup signature and the original table intact. Verify a readable WAV or AIFF, source channel and offset before loading. Only generated private declarations reach the session evaluator. Require successful initialization before preparing new private definitions, then publish the binding with the matching Score revision. Superseded and rejected loads cannot replace accepted sound. Pending instrument text still requires Apply.

The graph retains old tables for sounding voices and reuses resident bindings on history restores. Limit replacement loads to 64 tables and 33,554,432 sample values per session, counting attempted evaluations because initialization can partially succeed. On exhaustion, ask the user to reopen Project Audio. A new session starts from authored content. File selection changes the next attack, including loop restarts. It does not retrigger an active voice or watch a file for changes on disk.
