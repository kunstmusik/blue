# Research decisions for standalone Clips control and feedback

These decisions use the release-fix baseline `75496385f`. Specs 124–126 establish the standalone owner, quantized launch, Track admission and reader behavior.

## 1. Stop an existing performance by publishing a revision

**Decision.** Use the existing Clips v5 full-set revision for Track Stop and Stop All. Retain other Tracks. Mark sounding targets with a new stop revision and the captured grid. Remove a waiting start. With None, remove target instances on the next adoption. An empty desired set leaves the clock running. An idle scoped stop never starts a performance.

**Rationale.** Native adoption already fences the owner and predecessor, releases voices by clip instance, preserves retained cursors and records the requested stop frame. A matching cancel can clear a pending stop without reviving a completed cursor. The normal transport command owns teardown. A second clock or new native stop opcode would duplicate these behaviors. [Clip adoption](../../native/blue-engine/src/engine/RuntimeScoreClips.cpp) · [Session control](../../native/blue-engine/src/engine/RuntimeScoreSession.cpp)

**Ordering.** Register incoming commands with their target Tracks before the serialized preparation queue. Invalidate older intersecting launches, including a whole still-unpublished scene and its leases. A command already submitted to the engine must be resolved against its applied predecessor. Preserve accepted state if a replacement fails final validation. [Main command owner](../../packages/blue-app/src/main/clip-playback.ts)

## 2. Report the cycle the engine is rendering

**Decision.** Add an optional, bounded per-instance status query. Report the frame of native observation, the current cycle's phase and duration, its content revision, and any pending stop. Use the playing cursor's actual content through an edit until the wrap that adopts its replacement. Preserve the old Clips v5 query byte for byte.

**Rationale.** Applied document or candidate revisions may precede audible adoption. Beat modulo the new clip length loses legato entry and the old pass of an edited loop. The native render path already captures clip membership with a fixed-size status exchange. Add scalars to that exchange, then serialize on the control side. Appending bytes to the v5 reply fails its strict queued-list decoding. The existing main poll can request the negotiated shape. [Native cursor and wrap](../../native/blue-engine/src/engine/RuntimeScoreClips.cpp) · [Wire decoder](../../packages/blue-engine-client/src/runtime-score-protocol.ts) · [Owner poll](../../packages/blue-app/src/main/engine-bridge.ts)

## 3. Project state once for all views

**Decision.** Join confirmed instance IDs to their scene, bin, Track and prepared source in main. Treat an active empty loop as a performed bin for progress and scene membership. A released reverb tail carries no scene membership. Join by original launch identity even if a row is reordered or renamed. Group actual contributors into silence, one row or mixed rows. A queued scene never becomes the playing row just because the user selected it.

**Rationale.** Main already owns launch origin, and the engine already determines when an instance starts or finishes. An amplitude meter or the last requested scene cannot identify a Keep Playing contribution. Share one ordered snapshot stream. A window may interpolate a recent anchor on its own clock for display, but only confirmed engine observations change state. Register once per renderer and animate just visible, sounding indicators. [Clip status hook](../../packages/blue-app/src/renderer/components/workbench/panels/clips/use-clip-playback.ts) · [Current grid](../../packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx)

## 4. Follow the source the listener hears

**Decision.** Keep the verified source mapping for each audible revision. Map direct Original playback from its actual start using source and output sample rates. For a prepared excerpt, project the derivative position onto its original sample-rounded interval and honor reverse. Legacy full-file playback applies the reader's authored offset, loop and EOF rules. The Sync head represents the nominal source position in a time-stretched recording. Overlap-add may mix multiple source samples at once.

**Rationale.** The editable AudioClip, its timeline start and a temporary derivative filename each lack information needed to identify the currently sounding source. Use verified original media identity, the render parameters and actual prepared lengths. Show a separate head over the recording. A current trim can still display the previous audible pass on the same recording. A relink, expired observation, silent EOF or an offscreen coordinate suppresses the head. [Reader generation](../../packages/blue-data/src/score/track/track-audio-playback.ts) · [Preparation](../../packages/blue-app/src/main/clip-stretch-preparation.ts) · [Waveform editor](../../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx)

## 5. Inspect only the selected target

**Decision.** Expose a read-only bin/scene assessment in main. Share the applicable project-profile, ownership, source and timing rules with final launch validation. Inspect only the selected scene's occupied bins or one selected bin. Coalesce repeated file probes within a request. Use bounded header inspection, original bin-anchor search precedence and the same format/excerpt validation. Mark checks that require compilation, an unverifiable observation or launch-time state as outstanding.

**Rationale.** Full preparation can execute project on-load scripts, compile an orchestra and render a private file. Doing this on selection would add work and change observable behavior. A mere source-class whitelist would label unresolved Instances, malformed scores and unusable files as ready. Resolve the existing canonical Instance chain and processor restrictions. Follow actual Track override and enabled Arrangement fallback rules, including numeric p1 and fractional/comma-separated instrument assignments. Show project, Track and bin causes separately. [Source qualification](../../packages/blue-data/src/clips/clip-playback.ts) · [Main preparation](../../packages/blue-app/src/main/clip-playback.ts) · [Audio observation](../../packages/blue-app/src/main/audio-file-access.ts)

## 6. Preserve the release and document boundaries

**Decision.** Use existing packages, stable project IDs, checked-in synthetic fixtures and stock Csound. Keep controls, timing and assessments in the performance or view that owns them. An authored change and its undo still use the existing document bridge.

**Rationale.** Java Blue Live, ordinary Score rendering, XML and standalone resources have no new field to exchange. Persisting a playhead, mute or eligibility flag would incorrectly dirty a project and could restore stale runtime state after reopening. All planned code stays within its existing component license. [Repository licensing](../../LICENSING.md) · [Previous standalone launch design](../125-clips-scene-authoring/plan.md) · [AudioClip playback contract](../126-audio-clip-tempo-sync/contracts/playback.md)

Distribution builds use the existing pinned stock Csound 7 SDK and run the copied sidecar’s runtime probe before packaging. Electron main owns the first-launch decision. An explicit unavailable voice-host result ends Clips startup before spawning the performance engine and releases any prepared audio leases through the normal launch cleanup. An omitted field leaves the existing v5 negotiation in charge. A superseded request still returns through the playback fence. The SDK declarations retain their existing provenance and Csound is supplied separately. [Release procedure](../../docs/release-guide.md) · [Native component notices](../../native/blue-engine/THIRD_PARTY_NOTICES.md)
