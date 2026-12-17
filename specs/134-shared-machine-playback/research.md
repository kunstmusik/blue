# Research — shared Machine playback and audition

**Baseline** `966fc6306`, 2026-12-16. The decisions below resolve preparation, ownership, timing, compatibility and resource lifetime for [Spec 134](spec.md). This is source review. The [validation guide](quickstart.md) defines the experiments required before enabling capabilities.

## 1. How can a failed audition leave music intact?

**Decision**. Keep the project revision and prepare a separate preview. Retain the sounding transport during preparation. Let the native performer own one ordered change at the start of a block. Preserve the existing project audio lifetime, independent input and effect state.

**Rationale**. [Main](../../packages/blue-app/src/main/main.ts) currently stops a prior audition and yields to an exclusive host. The [renderer](../../packages/blue-app/src/renderer/stores/playback-store.ts) discards the shared status even before the patch flush. Normal [shared publication](../../native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp) reconciles the project. It cannot silently stage a second timeline. The stock whole-Score performer advances its authored clock to sound notes and cannot provide this guarantee. [Project Audio](../../packages/blue-app/src/main/project-audio-coordinator.ts) already prevents reopening after a failed close.

**Alternatives**. Stop then Play loses the current performance on preparation error. A second device owner breaks Power and mixer continuity. All Notes Off also kills keyboard and Live input. Retain explicit exclusive audition only for a safely idle handoff.

## 2. Which events and clock belong to the preview?

**Decision**. Derive selected-only material on a detached graph with the original placement map and full routing catalog. Preserve absolute beats until processing and range selection finish. Use an independent preview clock with the effective project tempo integrated from the selected origin. Supply its own reader times, curve times and tail. Keep existing constant-tempo restrictions for regular shared Score and Clips.

**Rationale**. Java Blue `3ca3f405`, `blue-ui-core/.../RealtimeRenderManager.java`, clears layer mute/solo, renders the selected range once and adds mixer time. [Existing selection copy](../../packages/blue-data/src/score/audition-project.ts) preserves sibling extents but prunes Tracks and folds the tail into the window. [Shared Score](../../packages/blue-data/src/score/runtime-score.ts) requires constant tempo, uses a separate tail and rejects nested structures. Generalize the isolated projection and walk Track children as well as PolyObjects. A cold audition must avoid evaluating the whole Score. Prepare only required startup resources and selected sources. Defer full project generation to Play when needed.

**Alternatives**. Filtering admitted events loses muted selections and changes processor results. Passing the pruned copy directly can change routing and double the tail. Flattening against the first BPM changes timing. If the effective clock conflicts or cannot be represented, reject before takeover.

## 3. What should run, and how often?

**Decision**. Use existing [Machine](../../packages/blue-data/src/sound-objects/machine.ts) generation and the [occurrence finalization](../../packages/blue-data/src/sound-objects/sound-occurrences.ts) seam. Capture source results before destructive processing and collect surviving groups after outer processors. Supply runtime execution from main. Reuse results within their owning revision, including retry and media extension. Isolate ordinary CSD output from the shared collector.

**Rationale**. [CSD policy](../../packages/blue-data/src/blue-data/csd-policy.ts) currently prepares shared JavaScript and invokes a synchronous builder. [Provenance](../../packages/blue-data/src/score/runtime-score-provenance.ts) needs placement, repeat path, event and occurrence to distinguish simultaneous copies. Numeric private surrogates are local to a generation context. Java Sound generates a private note, ObjectBuilder evaluates the selected program then processes time, and Instance normalizes before applying its transforms. [Spec 119](../119-machine-consolidation/contracts/generation.md) defines the combined behavior.

**Alternatives**. Generating to probe eligibility repeats side effects. Looking up self by instrument number confuses ordinary notes. Installing all private code at startup activates inactive programs, changes dependency signatures and prevents later insertion.

## 4. Can the stock host replace private sounds safely?

**Decision**. Stage a bounded set of immutable definitions and per-occurrence contexts. Adopt with the notes and channels that reference them. Reuse compatible definitions, pin old generations through actual release, and reject unstageable changes with a restart reason. Prove initial adoption and compiler failure isolation under both 7.0 and 7.1 before enabling the feature.

**Rationale**. [Stock Orchestra revisions](../../native/blue-engine/src/csound/StockOrchestraRevision.cpp) provide ordered private slots and compiler checks. [Publication](../../native/blue-engine/src/engine/OrchestraRevisionPublication.cpp) handles one replacement. Its individual success cannot stand for an entire dependent batch. The existing [host](../../native/blue-engine/src/csound/RuntimeScoreHost.cpp) already tracks concrete activations. Reuse that ownership and the [7.0 compiler boundary](../133-share-bluelive-audio/contracts/engine.md).

**Alternatives**. Recompiling on each loop consumes finite compiler storage. A single mutable channel per library object loses phase in overlaps. Applying public Orchestra edits sequentially exposes partial results. Arbitrary running global initialization cannot be rolled back by replacing notes. Constrain live preparation to proven-safe bodies, classify dependencies before compiling, and distinguish a later runtime fault from rejected preparation.

## 5. What does an edit mean during an audition?

**Decision**. Freeze selected events and occurrence geometry while allowing compatible performance controls and explicitly applied definitions for future attacks. Reconcile authored Score changes independently for the next Play. Resolve controls by canonical Machine and stable parameter identity, then fan out to each compatible instance.

**Rationale**. [Machine editor patches](../../packages/blue-app/src/shared/project-editor/patch-score-objects.ts) are already authored edits. [Project reconciliation](../../packages/blue-app/src/main/project-runtime-reconciliation.ts) needs to reach many bindings. [Live Orchestra](../131-dynamic-orchestra-crud/spec.md) separates audible versions from drafts but addresses Arrangement and Track owners. Machine occurrences require their own lookup.

**Alternatives**. Rebuilding on each keystroke interrupts voices. Replacing the selection on every project edit makes the audition follow unrelated work. Undoing a playback action as project content would dirty the project.

## 6. Which compatibility checks must change?

**Decision**. Permit structurally valid Audio and Both Machine placements in Live when US5 lands. Replace the current mode-only prohibition across nested resource loading, insertion, linked replacement, mode edit and trigger. Check performance capability when preparing playback. Keep all XML tags, enum rules, defaults and historical conflicts intact.

**Rationale**. Java Blue at `3ca3f405`, last file changes `bc180456` (blueLive/LiveObject), `ecd8d3dd` (LiveData), `fbc76729` (Sound and ObjectBuilder), `c7b0d280` (Instance). LiveObject reads and writes the nested SoundObject through the reference map. [LiveObject](../../packages/blue-data/src/live/live-object.ts) currently rejects private modes even after successful class loading. See [119 ingress evidence](../119-machine-consolidation/research.md) and [Machine XML](../119-machine-consolidation/contracts/machine-xml.md). The expanded placement is an intentional supersession of the old Live restriction. Older Blue builds can reject such projects. Document that limitation and retain existing Java export diagnostics.

**Alternatives**. Relaxing just drag and drop can produce unopenable saves. Converting Audio to Score strips authored behavior. A project upgrader misses independent resource roots. Existing validated loading suffices.

## 7. Can Live and Clips share the same scheduler?

**Decision**. Share musical preparation and resources. Keep [Live](../../packages/blue-app/src/main/blue-live-trigger-controller.ts) on the independent input clock and [Clips](../../packages/blue-app/src/main/clip-playback.ts) on reserved project boundaries. Preserve actual launched loop mode through refresh.

**Rationale**. Trigger evaluation is fresh per accepted tick and may continue through audition. A Clip scene is an atomic sequenced choice. Preserve cycle output through repeated playback until an accepted refresh. New passes need fresh local phase even when compiled definitions are reused.

**Alternatives**. Treating every trigger as a Score revision would cancel Live during audition. Preparing each Clip independently at the boundary risks partial scenes. Replaying late ticks produces an audible burst.

## Implementation baseline for compatibility

Reviewed the Java readers and writers in Blue change `3ca3f405`. `Sound.loadFromXML` accepts the pre-2.6.0 `instrumentText` element and current nested `instrument`. Its writer emits the nested instrument and comment with the common ScoreObject fields. `ObjectBuilder.loadFromXML` maps the pre-2.7.2 `isExternal` value to EXTERNAL or PYTHON and reads current `languageType`, `code`, `commandLine`, `graphicInterface`, `presetGroup`, `comment` and `editEnabled`. Its writer emits the explicit language and current nested fields. TypeScript uses the existing strict Machine aliases and rejects conflicting representations even though the legacy Java loader can take the last value. Java `Instance` resolves library references from the enclosing reference map. Java `LiveData` reads legacy direct placements or `LiveObject` placements and writes bins and sets. The latter passes that same reference map to the nested SoundObject loader and writer. Java has no Machine output-mode rule at that ingress.

The existing TypeScript mode check runs after nested Live XML loading and applies recursively to Instances and PolyObjects. Removing the private-mode prohibition is a deliberate expansion of structural placement eligibility. It needs neither a project migration nor relaxation of malformed nested payload diagnostics. Existing Java compatibility diagnostics continue to govern export.

Java `RealtimeRenderManager.auditionSoundObjects` explicitly stops a running render, filters a copied Score, clears retained layer mute and solo, adds mixer extra time to the upper marker and starts a one-shot render. Shared audition retains selection isolation and one-shot timing. The shared device and independent Live inputs survive the takeover, and the mixer tail is counted separately from the musical range.

Before implementation, `pnpm --filter @blue/data test src/sound-objects/machine-xml.test.ts src/live/live-object.test.ts` passed 89 tests.

## External Machine command lifetime

Java `ObjectBuilder.generateNotes` expands BSB values before passing the author’s command line, duration and current project directory to the selected script engine. Its external failure identifies the ObjectBuilder and command. For live shared preparation the portable evaluator passes the expanded command input to the request-local host adapter. Electron captures the native project directory and request authority. The shared Node score host uses the same shell selection, PATH policy, UTF-8, file placeholders, exclusive reservations, output marker, and default 30-second timeout as ordinary CSD generation.

The external request owns each allocated temporary file and the child started with those paths. Success and command failure settle after the process closes. Abort and timeout terminate the captured process tree and settle after retirement, leaving no temporary files. A host authority change can reject before spawn or discard late output. A subsequent request gets fresh files and its own process. Tests inject a short timeout, abort an active request, refuse a stale request and compare UTF-8 output obtained in an explicit project directory.

Implementation is original within the existing MIT `@blue/data` and `@blue/score-host` scopes and the GPL-3.0-or-later Electron main adapter. It uses existing Node APIs and introduces no new dependencies or third-party material.
