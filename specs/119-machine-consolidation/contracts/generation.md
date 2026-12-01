# Machine Generation and Occurrence Contract

## Entry points and ordering

Machine participates in the existing SoundObject sync/async entry points and the existing outermost deferred-resource lifecycle. Normal CSD generation, standalone Score/Instance/container calls and preview/freeze paths must agree. The host provides JavaScript sessions, Java clients, external execution and file/layout preparation through existing interfaces.

The generation sequence is fixed.

1. Read detached authored state and select active paths from outputMode. Compile control substitutions as literal values only for an active custom source.
2. Generate one source batch exactly once. AUDIO uses the existing Sound duration/window behavior and never executes the custom source. SCORE/BOTH use the selected CSOUND_SCORE or SCRIPT source: CSOUND_SCORE parses authored note text, and SCRIPT uses the existing ObjectBuilder language bridge and score parsing behavior. BOTH does not add an automatic note.
3. Identify explicit self p1 tokens and bind them to the source occurrence before numeric processing. Ordinary notes retain ordinary intent.
4. Apply the generator's active source processor chain. For hybrid SCALE/repeat modes, measure the source batch's objective span at this point, before applying time behavior. Its origin is local beat zero, including leading silence.
5. Apply Machine-local time behavior and final offset, then outer Instance/container, Track and score processing in their existing order. Container transforms operate on note batches and their group descriptors together.
6. Select the surviving range and finalize groups after the outermost note processor. Bind real private instrument numbers, parameters, string channels and mixer associations once per group.
7. Collect private UDOs after score-added instruments exist, preserve early table reservations, and read final score table content during assembly. Existing global sections and always-on scheduling keep their established lifetimes.

Sync generation throws a recoverable runtime-required error when an active language or processor requires Java. It cannot return successful silence in that case. Async generation passes through runtime failures and preserves existing host binding semantics. An inactive language or disabled private payload is not an execution request.

## Output activation

| Output | Private instrument | Custom generation                | Result                                                                               |
| ------ | ------------------ | -------------------------------- | ------------------------------------------------------------------------------------ |
| AUDIO  | Enabled            | Skipped                          | One automatic self note with Sound's existing timing/window behavior.                |
| SCORE  | Disabled           | Selected note text/script source | Existing ObjectBuilder ordinary-target behavior; unresolved self output is an error. |
| BOTH   | Enabled on demand  | Selected note text/script source | Self, ordinary or mixed targets; no additional automatic note.                       |

SCORE does not compile the retained private template's orchestra, global sections, UDOs, always-on text, channels or automation. AUDIO does not evaluate retained note text or scripts, require their runtimes, or run the inactive Machine-local processor chain. Outer placement and processor behavior remains active. Shared widget values remain available in every output.

BOTH permits all-ordinary output without private allocation. Empty output or removal/retargeting of every self note allocates no private resources and cannot cause fallback automatic playback. Output selection is not a whole-score target rewrite. Existing clip mute applies independently.

## Authored note-text grammar

CSOUND_SCORE contains zero or more lowercase `i` events, with a joined or separate p1 token, followed by start, duration and optional pfields. Blank and comment-only text is valid. Reuse the existing supported quoted string fields, numeric fields, dot carry, `+` start shorthand, bracket arithmetic, pfield interpolation and continuation behavior. Self p1 adds the exact token grammar below. Timing must resolve to the existing supported finite note timing; negative duration keeps the existing tied-note convention.

Semicolon, line (`//`) and block (`/* ... */`) comments are supported through the current score parser. Statement detection must respect quotes, expressions and comments. A string field containing `f1`, or an unsupported-looking statement inside a comment, must not be rejected as a directive.

Reject actual non-note statements such as `f`, `t`, `s`, `e`, preprocessor directives and CSD section markup before the permissive legacy parser can discard them. Diagnose an incomplete event, unresolvable shorthand, malformed self p1 or unsupported statement with its source and line. Tables/global score remain available in the private instrument's existing global sections. SCRIPT retains its established ObjectBuilder output parsing and permissive non-note filtering for compatibility.

## Self-target syntax

```text
self-p1 = ["-"] "<MACHINE_ID>" ["." DIGIT+]
```

Valid score events include `i<MACHINE_ID> 0 1`, `i <MACHINE_ID> 0 1` and `i -<MACHINE_ID>.25 0 1`.

Destination selection is per note, for authored note text and every existing script language. A source may contain only self events, only ordinary events, or any mixture. There is no whole-generator target switch that silently rewrites every p1. For example, this generated passage drives the embedded instrument twice and instrument 7 once on a SoundLayer:

```text
i <MACHINE_ID> 0 1
i <MACHINE_ID> 1 1
i 7 0 2
```

On a Track with an assigned instrument, the first two events keep their private destination and the ordinary event follows existing Track assignment. Ordinary named targets follow the same existing placement policy. This supports the ObjectBuilder workflow alongside embedded-instrument generation.

Recognition applies only to the parsed p1 token after source evaluation. It never replaces source code, comments or arbitrary pfields. Ordinary `i1`, bare named `MACHINE_ID` and quoted `"MACHINE_ID"` retain their current target meaning. Quoted angle-bracket tokens, plus prefixes, empty fractions and scientific-notation self suffixes are rejected with a generated-score diagnostic.

In BOTH, `MACHINE_ID` is a reserved widget objectName. AUDIO has no custom score token substitution, so an imported Sound can retain a control with that name until a conflicting output transition. Existing SCORE imports using that control name retain literal substitution. A conflicting change to BOTH fails before committing. Unresolved self output from SCORE fails generation without discarding the saved program. Self-marker parsing applies to both custom source kinds and all four script languages.

Self intent is attached before substituting a reserved numeric surrogate. An ordinary numeric event equal to that surrogate remains ordinary. A processor changing only p1 sign/fraction may retain self intent. A processor changing its integral target or replacing it with a name clears the private binding while preserving that explicit post-processor destination against automatic Track reassignment. An originally ordinary assignable note retains its existing Track policy. Tests must cover both native processors and Java reconstruction.

## Shared clip envelopes

Every source hybrid has a fresh occurrence identity. Multiple self notes share its template, private number, parameter set and normalized envelope. Individual p2/p3 edits move/resize notes within that shared envelope. They do not independently restart it.

AUDIO derives the existing Sound follow-note binding behavior. Layer/Track/score processor shifts and Python reconstruction must continue to move that one-note envelope as they do in the corrected baseline. BOTH derives shared hybrid clip semantics. This internal distinction derives from outputMode and is not serialized as a compatibility flag.

For hybrid NONE, the full envelope uses the declared Machine duration and holds endpoints for generated tails. For hybrid SCALE/REPEAT/REPEAT_CLASSIC, it uses the processed source batch objective span before time behavior. Scaling transforms the origin and full duration once. Instance normalization shifts notes and the envelope by the same normalization offset; it must not infer the origin separately from the first surviving self note.

Each repetition remaps the source group identity once for the whole copied batch. REPEAT clipping changes audible extent without changing full curve speed. REPEAT_CLASSIC overlap receives independent identities and envelopes. A partial final branch must use the same group remapping as complete branches. Nested transformations compose without mutating descriptors still used by other groups.

At render seek, intersect occurrence extents and note windows with the selected range. Parameter evaluation uses the corresponding absolute phase, with bounded endpoint evaluation for future occurrences and tails. The range-relative note start and absolute parameter timeline remain distinct coordinate forms.

## Finalization and isolation

Group surviving self notes by explicit occurrence identity. Allocate exactly one instrument, one parameter set and one string-channel set for each group. An empty/removed/retargeted group allocates none. A hybrid SCALE/repeat source requesting private resources with a non-positive or non-finite source envelope span is rejected with a generated-score diagnostic. This includes an output consisting only of zero-duration self events at beat zero. Ordinary no-self output retains existing generator timing behavior. Restore p1 sign/fraction when binding a real number. Reuse deterministic CompileData reservations, preserving existing unrelated allocation and BlueX7/table behavior.

Private instrument IDs supply `<INSTR_ID>` and `<INSTR_NAME>` inside instrument and global code. Track IDs select mixer associations. Authored direct outputs and named sends retain existing behavior. Always-on sections retain existing scheduling, and use the correct Track association when routing.

Ordinary notes on a SoundLayer keep their targets. On a Track with an instrument, ordinary assignable notes receive that Track's runtime instrument number. Self notes preserve their private number. With no assigned Track instrument, ordinary authored targets are retained. A single class-wide preserve/assignable choice cannot replace this per-note contract.

Generated resources belong only to detached compilation state. Failure, cancellation, a filtered batch, repeated rendering and simultaneous independent render snapshots must not alter the authored template or leak parameter names into it.

## File audio, Java processors and entry-point coverage

Mixed Machine, AudioFile and FrozenSoundObject library graphs retain the existing deferred seek path. Full source generation needed to transform Machine groups must not drop active file notes or shift their seek coordinates incorrectly. Tests include NONE wrappers with a nested empty Instance that disables stable range-origin inference.

The Python processor's existing renderMetadataId map transports identity and timing provenance for returned notes. Reordering/filtering preserves surviving groups. A copied self note within the same source group shares its resources. Container repetition after Python processing forks the group. Missing/new metadata cannot be guessed from numeric p1 equality.

Preview, freeze and standalone generation use the same lifecycle. Hosts finish the runtime/session preparation before evaluation. No source generator is evaluated again for a repeat or range probe.

## First-release Live Space contract

Eligibility depends on actual Machine state and referenced objects, not constructor names. SCORE follows current ObjectBuilder triggering. AUDIO and BOTH are ineligible because the trigger path does not install their private resource groups. Retained inactive instrument content in SCORE does not make it ineligible.

Check loading, menus, library/BlueShare/clipboard/drag insertion, Instance references, template replacement, output selection and shared-library edits. Reject an incompatible final state before publishing the candidate or committing history. Existing runtime-unavailable diagnostics still apply to eligible score-only generators.

## Required correctness evidence

Three self notes at distinct internal starts plus an ordinary note must create one private instrument per occurrence. Two overlapping library Instances on different Tracks, each repeated three times, must produce six independent private groups with correct mixer associations. Cover short repeat points, classic overlap, nested scale/repeat, source leading silence, NONE tails, source NPC timing edits, selected starts/ends and empty output.

Exercise AUDIO, SCORE and BOTH independently of CSOUND_SCORE/SCRIPT and script language selection. A retained throwing script or Java-requiring local processor must not run in AUDIO. Retained private code must not emit resources in SCORE. BOTH self-only, ordinary-only, mixed and empty outputs must have exact note/resource counts with no extra clip note. Cover switch-away/switch-back, retained timing and runtime detection.

Also cover numeric-surrogate collisions with ordinary notes, p1 sign/fraction changes and explicit retargeting, Python copy/reorder/filter, removed self groups, conflicting UDO names, late tables, mixed file seeks, sync/async equivalence, deterministic rerenders and counting-script evaluation exactly once per source request.
