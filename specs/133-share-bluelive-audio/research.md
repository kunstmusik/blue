# Research for Spec 133

Review basis: Blue `8b885229b`, Java Blue `3ca3f405` and the decisions on 2026-12-14. This records design decisions. Runtime experiments and evidence belong to the implementation tasks.

## One owner, two reasons to stay on

**Decision.** Extend [ProjectAudioCoordinator](../../packages/blue-app/src/main/project-audio-coordinator.ts) with an explicit Power hold and transient active uses. Project Audio owns device acquisition, retirement and replacement. Attach Live consumers through [SharedProjectPlayback](../../packages/blue-app/src/main/shared-project-playback.ts) and the captured EngineBridge session. Publish readiness and capabilities to every window from one snapshot. Retire Blue Live as an exclusive owner. Leave whole-object audition's exclusive path intact and decline an interruption of occupied live input.

**Rationale.** Today audioOn prepares only in Always On and inUse observes transport and pending Tracks. The current Live toolbar calls yieldForExclusive, creates a separate bridge and duplicates control sync, gates and output. A saved preference must remain distinct from a deliberate Power on and from a transient incoming note. Off immediately invalidates all three uses in that generation. An automatic start can end only once transport, pending batches, held inputs, scheduled Repeat and owned releases settle. An explicit power hold survives Stop. Editing or hovering alone has no cost when cold.

**Alternatives considered.** Switching everyone to Always On removes the cold workflow. Pointing two independently managed sessions at the same device preserves the ownership race.

## Parked audio and whole Scores

**Decision.** Prefer the ordinary shared host even with no Tracks. Compile the original project instruments, globals, tables, helpers and mix once. Maintain separately testable startup and sequenced events. On a project whose Score needs whole Csound interpretation, use a coordinator-owned live-only preparation for a powered idle performance if shared preparation fails. Reuse Blue Live generation for its required globals and always-on sources, omitting timeline placement, old device arguments and blanket turnoff helpers. Use regular realtime settings. Describe an unavailable join before a user chooses to stop or switch. Ordinary cold Play retains the stock Score path. Provide direct evaluation on a running stock host too.

**Rationale.** A stock Score loads the score in advance. WaitForScore in [CsoundEngine](../../native/blue-engine/src/engine/CsoundEngine.cpp) sleeps until Play and the single-run host retires on terminal Stop. Advancing it to hear a note can consume authored events. Only advertise live readiness on a performing host that can actually accept input. Exact-release support must be demonstrated before advertising managed inputs on a stock run. A stock-only score must never prevent a zero-Track Live set from being played on its own.

**Alternatives considered.** Waking a sleeping stock performer, suppressing score reading while its clock advances, or silently bouncing a running project risks skipping music. Compiling two engines violates single ownership. Preserve the ordinary project macro environment on a shared or stock Score. Preserve Blue's built-in BLUE_LIVE macros only on the legacy live-only preparation, where they cannot alter Score versus disk output. User-supplied Live flags are ignored everywhere.

## Trigger, Repeat and routed notes

**Decision.** Keep Java Blue's selected and column-major enabled generation, cell-local processors, NoteList timing and scaling by 60 / tempo. Preserve [isolated batch preparation](../../packages/blue-data/src/live/blue-live-trigger.ts) and expose its prepared rows before text formatting. Preserve named and fractional targets, string fields, finite notes and supported holds. Resolve once against the installed target catalog and accepted Orchestra revision. Main captures a document revision for asynchronous preparation and a separate cancellation fence. Reserve one complete batch before publication. Preserve the existing empty-set no-op. Stageability ends at admission, since user instrument initialization can fail after dispatch.

**Rationale.** Java references under blue-ui-core include BlueLiveTopComponent, BlueLiveBinding and RealtimeRenderManager. Under blue-core, LiveData and LiveObjectBins define legacy cells, settings and sets. MidiInputProcessor defines note conversion. Existing [trigger scheduling](../../packages/blue-app/src/main/blue-live-trigger-controller.ts) arms saved Repeat and queues overdue work. The new explicit session arm prevents sound at project open. The next due tick reads current settings and skips elapsed or busy ticks. A saved flag never issues an input command on load or Undo.

**Alternatives considered.** Sending every cell as opaque text defeats cancellation of future starts. The old decimal MIDI pitch tag can alias multiple inputs and a new definition can receive an old note-off. Retain current MIDI mapping and controller scope, with an owned token for each held attack. No new MIDI mappings.

## Managed voices and explicit evaluation

**Decision.** Negotiate independent managed performance and direct evaluation features. Extend the existing activation API with a separate collection of live starts and exact voice releases, keyed by session, owner and token. Reuse scheduled versus audible timing and the applied instrument map. Use a prepared catalog and capacity accounting derived from host limits. A saturated input refuses a whole batch before touching the timeline. Keep managed work independent from sequenced releases and resolve lifecycle errors by receipt.

**Rationale.** [RuntimeScoreHost](../../native/blue-engine/src/csound/RuntimeScoreHost.cpp) already tracks exact activations, but the ordinary dispatch path expects numeric fields and positive durations. A missing Clip ID in shared voice storage currently implies sequenced Score. Extending the existing helper and keeping separate ownership avoids cutting live voices on loop boundaries. Preserve meaningful p1 and p3 values at the instrument. Verify named targets, text fields and held notes on stock 7 before committing to a wire representation.

**Decision.** Send explicit orchestra and score text to the active instance on a serialized engine command path. Use the existing Csound loader with a safe compilation boundary, reacquire invalidated channel bindings and surface callbacks. Do not examine the language, whitelist opcodes, suppress structural edits, run Apply qualification or demand stopped transport. Protect only message integrity and session identity.

**Rationale.** The existing compileOrc performs startup work and rejects managed hosts. readScore rejects post-start shared input. Csound's event-string API has no success return. A receipt can report submission and correlated errors, never promise future musical success. Exercise malformed score input in an isolated child. If user code exits or breaks the engine, retire the session truthfully. Raw code may intentionally change Blue-owned behavior. Unauthored mutations have no automatic disk equivalent.

**Alternatives considered.** Deleting the current guards would expose startup resets. Treating Evaluate as validated instrument Apply would restrict the requested live coding workflow. Do not reuse raw evaluation to implement managed notes.

## Piano Roll audition

**Decision.** Factor single-note expansion from [PianoRoll](../../packages/blue-data/src/sound-objects/piano-roll.ts) and resolve through the existing editor identity. Follow Java blue-core soundObject/PianoRoll.java and blue-ui-core PianoRollCanvas.java for scale, transposition, frequency, pitch-class and MIDI encodings, discrete fields and default values. Preserve individual template overrides. Resolve an Instance to its content while retaining its placement and Track. Use the installed assignment for that context, never an unrelated focused MIDI target.

**Rationale.** The header currently only displays pitches. NoteCanvasMouseListener owns the grabbed index and temporary create or move state. Share a per-editor gesture owner across header and canvas. Real transitions between pitches update audition. Draw keeps the existing time and duration edit rules, with any vertical sweep during creation affecting preview only. Expand each preview voice at local zero with its own fields. Skip whole-list processors. For an existing selection use direct time overlap with the grabbed note, following the selectable overlap behavior described in the [REAPER user guide, p. 247](https://dlz.reaper.fm/userguide/ReaperUserGuide762x.pdf#page=247). This keeps a selected chord audible while preventing an entire melody from sounding together. This is an original Blue interaction change. No outside code or assets are incorporated. Release early on pointer end. Whole-object audition remains available for the full processor chain.

**Alternatives considered.** A hardcoded MIDI note ignores custom tuning and instrument fields. Whole-object audition takes the transport and fires unrelated notes. Arbitrary duration replacement can change envelope behavior.

## Implementation baseline

At Blue `88a99a1a0`, the license scope map, package manifests, local notices and agent guidance require original GPL-3.0-or-later app code and original MIT data, client and engine additions. No Java source, third-party code or assets are incorporated. Java reference `3ca3f405` supplies behavior only. Use `pnpm --filter @blue/data test src/live-data.test.ts src/live/live-object-set-preservation.test.ts`, `pnpm --filter @blue/app test src/main/shared-playback-compatibility.integration.test.ts src/main/shared-playback-parity.integration.test.ts` with the local Release sidecar and the registered CTest probes as the starting checks.
