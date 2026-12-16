# Can Csound analyze a live instrument edit?

**Decision.** Move toward Csound reporting the operations and operands in a proposed instrument. Keep Blue responsible for deciding which operations can run on the current routes and schedule. Keep the shipping Apply path unchanged until analysis is isolated from the performing instance. A rejected draft can affect later notes even if Blue never compiles that draft.

## Follow-up in Blue

The [engine implementation](../../docs/blue-engine.md#reusing-installed-dependencies) now inspects Csound's compiled private instrument after the protected compiler call and before publishing it. It follows already installed UDO identities and operand bindings. It never submits a speculative UDO or global definition. The discussion below records the earlier raw parser experiment and remaining work for a general analysis API.

## What the experiments established

The experiments used stock double-precision Csound on macOS arm64, with the library reporting [7.0 build 67fc4649e](https://github.com/csound/csound/tree/67fc4649e57396bebae029249e789911b6483981) and [7.1 build af9c7fcbb](https://github.com/csound/csound/tree/af9c7fcbbc43865cced75663e66594dc8b8d5a12). See the [standalone probe](../../native/blue-engine/tests/probes/orchestra_tree.cpp) and [reproduction steps](#reproduce-the-observations).

### Good edits can use the parsed tree

In a disposable Release build I changed just the final compiler call in [StockOrchestraRevision::prepare](../../native/blue-engine/src/csound/StockOrchestraRevision.cpp). The experiment kept the existing admission checks, reserved a private address and generated the real Blue voice wrapper. The replacement compiler call worked in three steps.

1. Parsed the exact wrapped string with `csoundParseOrc`.
2. Checked for one top-level definition at the expected address with one `blueOrchestraVoice` and one `blueOrchestraTime` call.
3. Called `csoundCompileTree(cs, tree, 0)` on that same instance, deleted the tree and ran the usual instrument-table replacement and publication checks. A null parse followed the failed-compile path.

| Check | 7.0 | 7.1 |
| --- | --- | --- |
| Native `OrchestraOrderTests`, direct and mixed, cold and warm | Pass | Pass |
| [Live edit matrix](../../packages/blue-app/src/main/live-orchestra-parity.integration.test.ts) against a single disk CSD | 62/62 | 62/62 |
| Standalone `compile` probe, first sample after tree deletion | 0.125 | 0.125 |

Both engine lifetimes ran on the null backend. This establishes sample equality for the admitted fixtures. It does not measure hardware deadlines, prove that the old checks can all be dropped, or establish safe behavior for arbitrary drafts. The temporary compiler variant was never staged in the app.

### Parsing can change a running program

Each row below started in a fresh process. Both libraries produced the same results. The probe plays the consumer for one control block and multiplies the first sample by 128 to recover the test value.

| Experiment | Later consumer |
| --- | --- |
| Reference an absent macro | Compilation failed |
| Parse a macro definition followed by an invalid instrument | Parsing failed, yet a later instrument referencing that macro compiled and produced 42 |
| Install a UDO returning 77 | A new caller compiled and produced 77 |
| Install that UDO, parse a replacement returning 42, delete the tree without compiling it | A new caller compiled successfully, then failed initialization and produced silence |

The UDO case matters even with private instrument numbers. The draft changed how a later caller resolved the opcode. Keeping the previous instrument address cannot repair that.

In an additional isolated failure test, a missing include passed to the raw parser on a second Csound instance terminated the disposable process on both builds. Calling `csoundCompileOrc` instead returned an error in the tested configuration. This failure case is intentionally absent from the routine probe. Keep preprocessing and file access under explicit control. A second instance in the engine process does not contain a process failure.

### What the tree actually contains

The [public compiler header](https://github.com/csound/csound/blob/67fc4649e57396bebae029249e789911b6483981/include/csound_compiler.h) exposes tree links, tokens and the parse/compile/delete functions. In the [7.1 parser](https://github.com/csound/csound/blob/af9c7fcbbc43865cced75663e66594dc8b8d5a12/Engine/new_orc_parser.c#L330-L477), verification and optimization precede the returned tree. The [normal compilation path](https://github.com/csound/csound/blob/af9c7fcbbc43865cced75663e66594dc8b8d5a12/Engine/csound_orc_compile.c#L3084-L3144) keeps these steps under Csound's error handling.

| Source or observation | Consequence for Blue |
| --- | --- |
| `eventLevel:i = p5` | The current prefix scan rejects this legal local. The tree identifies it as a destination of `=`. An actual `event` appears as a call. |
| A string mentioning `event`, block comments mentioning `schedule` | The string is one operand and the comment contributes no call. Blue can stop treating the words inside either as dependencies. |
| `OurFX(zdf_ladder(vco2(...), ...))` | Three calls are visible in order. In a separate overload probe, both typed calls to the same UDO used the same operation name. Spelling alone cannot identify the selected definition. |
| `p1 = 1`, `nchnls:i init 5`, `gaBus += aSig` | The write target is an output in all three cases. The last operation appeared as `##addin`. A route check must also verify which bus and which operation the wrapper allows. |
| `loop_lt ((nchnls)), 1, 0, Here` | Csound exposes `nchnls` as the first **input**, yet the opcode increments it. A visitor that checks only outputs misses this write. |
| `outch 1, aSig, 2` | Parsing succeeds with three input operands. Blue can check pairing on the operand list before the note reaches performance. |
| `for` over a local array | The tree contains synthetic labels, array access and a generated loop. The array destination's numeric tag was 327 on 7.0 and 326 on 7.1. Some synthetic nodes report line 0 or −1. |

Avoid hard-coded parser token numbers, assumptions about temporary names, and casts of `TREE::markup`. The SDK describes that field as temporary. A generic tree traversal cannot establish every global binding, plugin side effect or mutable operand. A successful parse establishes neither isolation nor a rollback mechanism.

## Which checks can move?

| Existing responsibility | Proposed owner |
| --- | --- |
| [TypeScript voice scan](../../packages/blue-data/src/blue-data/live-orchestra-plan.ts) and [output tuple scan](../../packages/blue-data/src/blue-data/live-orchestra-fixed-bsb.ts) | Move call recognition, read/write positions, typed tuples, loop syntax, UDO references and direct output argument counting to one native analysis result. Remove the stock-opcode spelling exceptions when resolved bindings are available. |
| [Native body checks](../../native/blue-engine/src/csound/StockOrchestraRevision.cpp) from `reservedHostName` through `voiceBody` | Roughly 190 lines mix text parsing with policy. Replace the text traversal. Keep decisions about protected writes, ownership, output order, external operations and host calls. That count includes policy Blue still needs. |
| [Generated scope lists](../../native/blue-engine/src/csound/LiveOrchestraScope.h) | Apply policy to resolved calls. Retain knowledge of mutable inputs, scheduling, clock, tables, channels and I/O until Csound supplies reliable effect information. Unknown plugins need a conservative outcome. |
| [Blue output expansion](../../packages/blue-data/src/blue-data/blue-mixer-out.ts) | Blue still owns `blueMixerOut` and route expansion. Preserve strings and comments through ordinary and live generation first. Today's line comment stripping can cut a literal containing `;` or `//`, and whitespace normalization can alter comparisons inside strings. |
| [Startup layout](../../packages/blue-data/src/blue-data/csd-policy.ts) and [shared eligibility](../../packages/blue-app/src/main/runtime-score-candidate.ts) | Keep fixed/editable/pinned classification, helper order, signature, musical clock, seed policy and fallback. An instrument tree cannot validate Global Score. New project UDO/global support also needs startup admission, definition identity and transitive dependency checks. |
| [Mixer effect preparation](../../native/blue-engine/src/csound/StockColdMixer.cpp) | Evaluate separately. Port binding, macro environment, effect ownership and state lifetime differ from a voice replacement. |

## Recommended next experiment

1. **Compare decisions without changing playback.** Start with Apply on an already reserved site. Use a disposable analysis process with a fresh Csound instance, no DAC and no performance. Reject includes and unapproved preprocessing before parsing. Match the performance's engine build, plugin set, options, wrapper opcodes, settings and approved declarations. Loading a whole project just to analyze a voice could execute global initialization.
2. **Return facts, never tree pointers.** Report the exact candidate and dependency revision, definition kind and ID, resolved calls and signatures, global reads/writes, p-field destinations, mutable inputs, output arguments, source positions and unknowns. Bind the result to the same project, session generation, owner, route, wrapper and startup dependencies. Discard stale results on edits, undo, stop or audio replacement. A crash, timeout or ambiguous binding leaves the old sound intact.
3. **Validate both acceptance and refusal.** Include the fixtures above, mislabeled routes, extra definitions, calls through UDOs, changed globals, named targets, plugin changes and a corrected edit after rejection. Test the next newly compiled caller as well as sustained notes. Keep exact disk comparisons in both lifetimes. Measure worker startup and Apply latency separately.
4. **Negotiate the capability.** Once parity and rejection evidence hold, use one native decision for eligible edits. Keep the current path for earlier engines. For startup, move analysis before address allocation and fallback before retiring the shared TypeScript validators. Preserve the current compiler call on the live engine for approved, unchanged source until a transactional alternative is available.

For Csound itself, the most useful addition would be a supported analysis or validation callback inside the protected compile operation, after semantic resolution and before publication. It needs stable declaration identities, resolved operand access, call signatures and diagnostic locations. Rejection must discard provisional registrations and preprocessor changes. This would avoid a second parse and the need to infer compiler internals. A callback that merely exposes the current tree would still leave the state-leak problem.

## Reproduce the observations

Use a matching Csound 7 SDK and library. These commands build only the standalone probe on macOS. For Linux, use the corresponding include directory, shared library path and `-ldl`. The probe runs only built-in fixtures. Expected diagnostics from the failed macro and rejected UDO tests are evidence to inspect.

```sh
framework=/Library/Frameworks/CsoundLib64.framework
work=$(mktemp -d)
c++ -std=c++17 -I"$framework/Headers" native/blue-engine/tests/probes/orchestra_tree.cpp -o "$work/orchestra_tree"
for mode in inspect compile macro-control macro udo-control udo; do
  CSOUND7RC='' OPCODE7DIR64="$framework/Resources/Opcodes64" \
    "$work/orchestra_tree" "$framework/CsoundLib64" "$mode"
done
```

The probe uses original Blue test code under the native component's MIT license and dynamically loads the user-supplied Csound SDK runtime. No new dependency or Csound implementation source is distributed. The standalone probe exercises the tree and state controls. The separate temporary engine experiment above used the existing Blue test harness.
