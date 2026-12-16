# Shared Score and Clips playback

**Spec 129** · **Release** Blue 3.0.0 · **Branch** `codex/clip-launcher` · **Created** 2026-12-07 · **Status** Implementation closed, stable qualification pending

A composer can improvise on a Track while its arrangement keeps advancing. Launching a Clip selects what feeds that Track. **Return to Score** rejoins the written music at the current playhead. The rest of the project keeps its timing, routing and sound. Both actions must work in **Render on Play** and **Always On**.

Desktop playback uses the shared engine for Score and Clips. Implementation
is closed with [automated playback and render evidence](quickstart.md#implementation-closeout).
The [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md#physical-audio) tracks physical
output qualification for SC-005.

## User Scenarios & Testing

### User Story 1 — Switch one Track out and back in both engine modes (P1)

Start an arrangement with drums, bass, project automation and a shared reverb. Queue a bass fill late in bar 4, then Return to Score for bar 7. The audience should hear a single uninterrupted performance. This is the first independently useful release increment.

**Independent test.** Use a deterministic eight-bar arrangement in four-four time. Run once from a cold start in Render on Play and once in an already running Always On project. In each run compare the entire master, through the last reverb tail, with one standalone Disk CSD that plays the same actions from the same starting state.

1. Given both Tracks follow Score, when the performer requests a bass Clip before bar 5, Bass keeps its written part until the downbeat. At bar 5 the Clip starts once and the written bass onset there is suppressed. Drums sound their downbeat once. The mixer and automation continue through the switch.
2. Given Bass is playing the Clip, when the performer chooses Return to Score for bar 7, the Clip releases at that boundary and the written bass onset plays once. The clock, Drums and the existing reverb tail continue. Returning over the middle of an ordinary instrument note waits for its next authored onset.
3. Given another Track plays the same instrument number as Bass, when Bass switches, only its departing sequenced voices release. Their normal releases can ring. Other Tracks and independently held input, where supported, retain their voices.
4. A performer can see which Track follows Score, plays a Clip or is stopped in Clips, and which change is waiting. Cancelling a queued Return leaves the Clip playing. Immediate Return takes the earliest eligible audio boundary. All these actions work by keyboard in the docked and detached Clips panel.

### User Story 2 — Return to a long audio part at the playhead (P2)

A composer launches a fill over a recorded stem and returns halfway through its fade. Hearing the sample and fade that belong at that position makes a stem as useful as a note-based Track.

**Independent test.** Use a stem with identifiable pulses, a channel edit and a long fade. Switch away and return mid-stem in both modes. Repeat for Original, Sync and Re-Pitch using the same project media and settings for the reference render.

1. Return, Play from a selected start, Seek and a normal Score loop enter an overlapping eligible AudioClip at the correct source position with the remaining duration, direction, channel routing, gain and fade phase. A prepared excerpt preserves the audible pitch/stretch and interpolation history.
2. Two readers of the same file on different Tracks can overlap. Switching one leaves the other's position intact. Missing media or an unprepared revision leaves a requested transition unapplied and the current sources sounding. The reason identifies the affected Track or asset. A change targeting an already running clock retains the crossing promised at request time even if preparing the audio spans a bar.

### User Story 3 — Start in Clips, join Score and direct a scene (P2)

A performer starts with a loop, brings in the arrangement, and returns multiple Tracks together. A common musical clock matters even while the arrangement is silent.

**Independent test.** In each mode, launch from rest, then join Score while the Clip loops. Launch a scene with a new Clip, a Stop and a Keep Playing cell. Queue Return All, cancel and retry. Seek and wrap during a second pass.

1. The first Clip starts the musical clock with Score inactive. Score Play joins at the current position on Tracks following Score. A Return made before Score joins marks the Track as following Score and leaves it quiet until Score participates.
2. A scene applies its eligible Clip and Stop cells at one boundary. Keep Playing leaves the Track's previous source alone. A cell that fails preparation rejects the whole requested scene and preserves every prior source. A later request can replace an earlier pending action on its target.
3. Track Stop selects **Clips stopped**. Ending a One-shot also leaves that Track in Clips stopped. Stop All Clips stops launcher-owned Tracks and cancels pending launches while the Score Tracks continue. It leaves the clock running. Return All brings the overridden Tracks back on one boundary. Ordinary Transport Stop ends the musical performance and resets Tracks to Follow Score.
4. An explicit Seek cancels waiting changes. At a normal Score loop, queued changes can still land at the next eligible crossing. Running Clips retain their local phase across either action. The active launcher can continue beyond the final Score event. An explicit bounded render or transport end still ends at its chosen boundary.

### User Story 4 — Choose when Blue runs audio and keep existing projects playable (P2)

A performer wants a live set ready for immediate input. A composer with an expensive orchestra wants to edit silently and render at full quality even if synthesis is slower than realtime.

**Independent test.** Open a large project with Render on Play, edit and Undo, cancel a slow start, then render a selection to disk and play the finished file. Repeat opening and stopping a qualified project with Always On enabled. Open a legacy zero-Track Blue Live Set and a Score requiring whole-project rendering.

1. Render on Play is the default. Editing a newly opened project leaves its orchestra unloaded and device free. First Play or Launch prepares the current revision. Cancel, Stop, project switch and device loss during preparation cannot later start the abandoned performance. The last explicit use releases audio. A natural Score completion honors its configured tail.
2. Always On keeps the enabled active project's audio ready while transport is stopped. Opening or enabling audio does not start the arrangement. Transport Stop parks the tracked Score engine and preserves its sounding mixer tails. A Track-free Score that needs the complete Csound Score uses Csound's score performer, which must be replaced after Stop or natural completion, so Always On prepares a fresh parked engine for that project. Audio Off and project replacement release the old device. A mode change takes effect at a safe stop or the next activation.
3. The app remembers one audio mode for all projects, including unsaved projects and Save As destinations. Changing the mode or performing leaves the project clean.
4. If the running project, device, or engine cannot support a shared performance faithfully, the musician sees a specific reason and can correct it and retry. A failed join never stops a healthy performance. F9 remains ordinary project playback and Shift+F9 can finish a slower-than-realtime disk render before playing it. Legacy Blue Live remains usable with its saved Sets and no Tracks.

### Edge Cases

- An explicit Stop on a scene cell can silence a previously Score-following Track. Stop All Clips leaves other Score Tracks eligible. A repeated Return on a Track already following Score is harmless.
- Superseding or cancelling a waiting scene member on one Track leaves unrelated members due on the original boundary. A request arriving on a release, wrap or incoming note boundary produces a single audible decision. A quantized change and a Score downbeat at the same musical position share one audible boundary, including when the project rate rounds that beat slightly earlier or later. A request arriving after that boundary has already rendered is offered the next crossing. Once a boundary has been accepted, late preparation cannot silently move it to a later bar. A stale acknowledgement, launch or cancel from a detached panel cannot alter a newer request, restarted transport run or session, including when Always On reuses the graph.
- Score automation keeps its arrangement position while Score participates. Track event-mode and audio-mode mute/solo retain their established meanings across a switch. Deleting or undoing a Clip, Track or linked definition reconciles the current performance by its identity. Undo never replays an old gesture.
- A long-running engine can contain sound from earlier input. An exact comparison includes the inputs, elapsed processing and tails that produced its starting state. A Track-free project can use the shared scheduler when eligible. When it requires the complete Csound Score, Blue saves a new render start without interrupting playback and explains how to use Stop and Play.
- A single click on the root Score ruler sets the render start and clears the old range. During shared scheduled playback, seek once to the accepted beat, including a repeated click and a click beyond the previous range. Preserve pause, the running audio session and Clip phase. A newer click supersedes outstanding work. Rejected changes, range drags and history replay issue no click seek.

## Requirements

### Functional Requirements

- **FR-001** Offer Render on Play and Always On with the start, stop, device and preference behavior in US4. Both must be selectable through the application and support the complete handoff and Return workflow on a supported device.
- **FR-002** Use one audible project performance, transport and mixer for shared Score and Clips. Allow one sequenced source per Track. Preserve unrelated Score material, independent voices, effects state, automation and project routing.
- **FR-003** Offer per-Track Return to Score, immediate Return and Return All. Default Return follows the launch grid. Use the current meter for a bar and the earliest eligible audio boundary for None. Release the departing source before dispatching the new source's boundary onsets exactly once.
- **FR-004** Preserve Clip launch position choices, individual lengths, Loop/One-shot, direct sounding-bin Stop and existing cancel/replace controls. Apply a scene or Return All as one audible change. A rejected or cancelled change preserves the previously applied state.
- **FR-005** Support Clips-first startup, Score joining in place, a running silent grid after Stop All Clips, and the defined end, loop and Seek behavior. Rebase Score timing to the actual playhead independently of how long the audio device has been open.
- **FR-006** Resume an eligible spanning AudioClip at the correct sample and processing phase. For an ordinary instrument note already under way, wait for its next Score onset. Preserve a qualified instrument's authored event values, release behavior and execution order.
- **FR-007** If the audio engine itself fails after it begins a change, show the performance as failed and offer recovery from a known state. Show pending and applied source, target Track and actionable failure in every Clips view. Confirm playing or following only after the audio performance accepts the change. A newer session or request takes precedence over late feedback.
- **FR-008** Reconcile committed project edits and Undo/Redo through existing history. A Return uses the latest accepted Score revision at its boundary. If an intervening edit cannot be prepared for that boundary, reject the Return and keep the Clip playing. An edit to an overridden Track must not start it. Removing a playing Clip leaves Clips stopped. Removing a Track retires only its ownership.
- **FR-009** Use the shared project-audio owner for realtime Score and Clips. Play Track-free Scores with ordinary Csound Score semantics. Preserve legacy Blue Live, audition and offline rendering. Determine eligibility before changing an active source. Explain any unsupported material or incompatible synthesis settings and preserve the selected project profiles unless the musician explicitly edits them.
- **FR-010** Every qualified performance must match the decoded output of **one standalone Disk CSD** for the same project, applied actions, settings, inputs and initial history, through the last tail sample. The CSD must replay from the declared media and plugins outside Blue. Preserve enough ordered evidence to verify the performance.
- **FR-011** Transport Stop cancels requests and resets sequenced sources. Audio Off and project/device changes retire the old session. Discard stale completions. Scoped launcher commands must preserve independent monitoring or Blue Live resources where those inputs are available.
- **FR-012** Keep authored Score, Clips, Blue Live, exports and history clean of runtime choices. Keep the machine's engine preferences independent of the saved composition.

### Existing Behavior & Data Compatibility

Blue's Java Score and disk render actions establish ordinary playback, project settings, selected ranges and render-then-play. Java Blue Live establishes Sets and direct Orchestra targeting in projects without Tracks. Shared per-Track sequencing and parked project audio are intentional TypeScript additions. The existing Score, Clips, and AudioClip data remain authoritative. This feature adds no project XML or independently serialized resource fields or migration. Opening, playing, switching sources and changing local preferences preserve project data and dirty state. Existing project edit labels, commit→undo→redo behavior and stable references remain in force. Playback commands are transient. [Runtime Score](../124-runtime-score-scheduling/spec.md) · [Clips authoring](../125-clips-scene-authoring/spec.md) · [AudioClip timing](../126-audio-clip-tempo-sync/spec.md) · [Launcher controls](../127-launcher-controls-feedback/spec.md) · [Grid transfers](../128-library-grid-transfers/spec.md)

### Key Entities

- **Project audio session** owns device readiness and mixer continuity for the active project. Its lifetime may span several transport runs.
- **Musical transport** identifies its current beat, range, loop and whether the Score participates.
- **Track source** describes Follow Score, Playing Clip or Clips stopped. An outstanding change has a target and boundary alongside the currently sounding source.
- **Applied performance action** identifies what actually changed, in which order and at which audio frame, for feedback and a reproducible comparison.

## Success Criteria

### Measurable Outcomes

- **SC-001** In both modes the bar-5/bar-7 scenario produces exactly one incoming bass onset at each switch, uninterrupted drums and automation, and zero transport restarts or duplicate notes.
- **SC-002** For each qualified synth and audio case in both modes, the master and a standalone Disk CSD have the same frame count and zero difference in every channel from the first frame through the final tail. Cover a cold run and a warm run with reproducible prior history.
- **SC-003** Every supported scene, stop, Return, cancellation, rejection, join, seek and wrap in the acceptance scenarios produces the specified Track state and sound. Docked and detached panels agree after each applied action.
- **SC-004** Silent editing in Render on Play uses zero active project audio devices. Completing a bounded performance, switching projects or cancelling a start leaves zero stale starts. Always On holds one project output across Transport Stop and releases it on Audio Off.
- **SC-005** A packaged build on each supported desktop platform completes both-mode handoff and Return under the documented reference device load with zero missed output deadlines or discontinuities. Offline correctness tests also exercise a project that takes longer to synthesize than its musical duration and plays the completed file at the correct length.

## Assumptions

- The tracked scheduler requires a fixed tempo and supported instrument events and file-backed Tracks with verifiable timing. Track-free projects can fall back to Csound's score performer to support its wider syntax, including sections and their tempo statements. Eligibility is visible at the point of use.
- Render on Play is the initial application-wide choice. Right-click Project Audio Power or use Settings → Realtime Render → Project Audio Mode to choose Render on Play or Always On. The choice describes how long audio remains active. Offline render-and-play is available in either mode.
- Capture into the Score, unrestricted live instrument/effect graph editing, full Blue Live engine consolidation and stopped-transport external-input expansion are separate work. Existing Blue Live and audition retain exclusive operation where currently required. All four stories are covered by this specification.
