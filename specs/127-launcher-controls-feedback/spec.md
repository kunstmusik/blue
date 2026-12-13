# Standalone launcher controls and playback feedback

**Feature 127** · **Branch** `codex/clip-launcher` · **Created** 2026-12-05 · **Status** Implemented and verified 2026-12-06 · [Qualification results](quickstart.md#distribution-qualification)

**Request.** Give a performer control over individual Tracks and the whole Clips grid, show what is actually playing, and explain why a clip cannot launch before the performer needs it on stage.

## User Scenarios & Testing

### User Story 1 — Stop the right Tracks and keep time (P1)

A performer plays one-bar drums under a four-bar bass phrase. They want to silence the drums at the next bar, leave the bass in phase, then silence the entire grid and launch again on the same clock.

**Independent test.** Run the two loops, queue a drum replacement, and use Track Stop, Cancel queued stop and Stop All Clips from the keyboard. Repeat with Launch Quantization set to None.

1. With the drum replacement waiting, Track Stop cancels the replacement and schedules the sounding drums to stop at the current grid boundary. Bass keeps its place. Cancelling that stop before it takes effect keeps the original drums in phase.
2. Stop All Clips applies the same boundary to every sounding Track and cancels starts already waiting. Once silent, the running clock advances. A later launch aligns to that clock. Transport Stop ends the performance and a fresh first launch starts immediately.
3. With None selected, Track Stop and Stop All take effect at the first available audio boundary. A direct sounding-bin Stop retains its immediate behavior on every grid. A stopped transport stays stopped if a stop control is invoked.
4. A slow preparation, an expired cancel from another window or a second press of Stop All cannot resurrect an earlier launch, stop a new performance, or interrupt an unrelated Track.

### User Story 2 — See the performance that is sounding (P2)

The performer wants to see an incoming bass still waiting, the outgoing bass still sounding, and where each loop is in its own phrase. The composer opening the bin’s audio editor wants to see the playback head over the source they hear.

**Independent test.** Launch one- and four-bar clips, switch bass halfway through its phrase using legato, and leave drums on Keep Playing. Compare the grid and a floated bin editor before and after the switch.

1. An incoming bin shows queued until its audible start. A playing bin keeps its progress while its stop is pending. Cancelling, one-shot completion and a confirmed stop remove the corresponding indication.
2. Each clip shows its own phase. A legato entry can begin in the middle. A queued edit to a loop changes its displayed length or source when the new pass actually sounds.
3. When all sounding bins belong to one scene, the grid identifies that row. If drums and bass come from different scenes, it shows a mixed performance and identifies both contributing rows. Silence clears the playing-scene indication. A running clock alone displays no banner.
4. The bin editor shows the playing source position for Original, Sync, Re-Pitch and reverse, including an excerpt that begins partway through a recording. The editing cursor stays where the composer placed it. Opening another bin or losing playback clears its old playback indication.

### User Story 3 — Know what can launch (P2)

A composer can store and arrange more kinds of material than the standalone launcher can play. Before a show, they want to identify an unsupported object, a missing file or a project setting that prevents launch, while keeping the material available for editing.

**Independent test.** Inspect a playable PianoRoll, a numeric GenericScore, a linked Instance, an unsupported generator, a missing AudioClip and a repaired AudioClip. Inspect a scene containing both playable and unavailable content while another scene is sounding.

1. Opening the grid, selecting a bin or scene, and editing leave it quiet. In standalone Clips, the musician can choose **Check Playback** from an occupied bin or scene menu. The result opens in **Output → Project Messages**. Launch still performs final validation.
2. After relinking a file or fixing an instrument assignment, the next requested check uses the current project. Changing the selection, revision, project or file location discards an unfinished check.
3. A scene with a known blocker identifies the affected Track and bin. Failure during final validation leaves the existing performance intact. Inspecting a bin, reading the diagnostic or navigating away preserves the project and undo history.

### Edge cases

- The clock crosses a boundary while a cancel is in flight. Confirmed engine state decides the result. An old cancel never silences material that started in the meantime.
- If the performer changes the grid after a Track Stop and then chooses Stop All, all still-sounding Tracks use the new common boundary. Repeating Stop All with the same covered Tracks keeps that boundary.
- If a first launch is still preparing, Stop can cancel that request before any sound or clock starts. With neither a performance nor a launch request, Stop is idle.
- Two Tracks address the same instrument. Stopping one releases only voices belonging to its clip. Release tails follow the existing musical release behavior.
- One-shots finish, empty loops continue, scenes mix Stop and Keep Playing, or an edited loop changes duration at its wrap. Feedback follows the applied result.
- An active loop containing rests or no notes still contributes its originating row. A release tail after the instance ends does not.
- A project switch, audio failure, detached-window close or loss of fresh timing data clears or marks stale feedback. Reopening a panel joins the current performance.
- A project with no Tracks keeps Blue Live and ordinary Score editing usable. An older Clips-capable engine continues its supported standalone operations and identifies features that need an engine update.

## Requirements

### Functional requirements

- **FR-001** Offer Track Stop in the Track header and Stop All Clips in the grid. Both buttons use a filled square beside their label. Expose both by keyboard and accessible name in docked and detached panels. Their targets are independent of current cell selection.
- **FR-002** Use the launch grid in effect when a scoped stop is requested. A bar boundary respects the project meter. None means the earliest available audio boundary. Existing direct clip Stop, queued-start cancellation and scene Stop/Keep Playing retain their behavior.
- **FR-003** Stop the active or waiting material on exactly the targeted Tracks. Cancel their pending starts or superseded preparations. A multi-Track scene preparation that cannot complete as requested is cancelled as a unit. Other already-running Tracks and unrelated accepted commands retain their state.
- **FR-004** Offer cancellation of an individual Track’s pending stop. Before application it keeps the outgoing clip at its phase. After application it leaves the Track stopped. A new launch can supersede that Track’s pending stop. Repeated stops coalesce, and cancelled incoming clips stay cancelled.
- **FR-005** Stop All Clips keeps an established standalone performance and musical clock alive, including when it becomes silent. Ordinary Transport Stop releases the performance. A scoped stop while idle performs no project or transport action.
- **FR-006** Distinguish queued starts, sounding bins, pending stops and idle bins, including outgoing and incoming bins on the same Track. Display authoritative transitions consistently in every open Clips view, with accessible text independent of animation or color.
- **FR-007** Show progress against the sounding clip’s own cycle and actual entry phase for all three launch modes. Reflect one-shot end, repeated wraps and loop replacements at their applied boundaries. Hold the last confirmed position in a muted bar, or clear the indicator if no confirmed position is visible. Resume when fresh timing arrives. Keep the grid and its controls stable through transient timing changes.
- **FR-008** Derive the playing scene from sounding source membership. Mark one originating row, multiple contributing rows and a mixed state, or silence. Waiting starts and Stop/Keep Playing cells alone do not identify a sounding scene.
- **FR-009** In the editor for a sounding bin AudioClip, map the playback head to that audible revision’s source time and direction. Preserve the independent edit cursor, selection and zoom. Hide the head when the displayed media cannot represent that audible revision.
- **FR-010** Offer an explicit **Check Playback** action before standalone launch. Write the current result, affected target and any remedy to **Output → Project Messages**. Browsing and editing must not trigger checks, show diagnostic banners or announce preflight status. A check must not start playback or execute project scripts.
- **FR-011** Keep existing live source eligibility and scene admission. A failed final check or command must leave existing sounds and accepted unrelated commands intact. All storable material remains available for editing, copying and Score placement under existing rules.
- **FR-012** Scope controls, asynchronous preparation, diagnostics and feedback to the active project and performance. Ignore stale results, restore current state on attach and clear it on teardown. When enhanced feedback is unavailable, explain it through **Check Playback** and retain supported standalone actions.
- **FR-013** Keep commands, state, timing anchors and eligibility assessments transient. Launch, Stop, cancellation and viewing feedback produce zero document edits and history entries. Existing authored edits continue to use their existing undo and redo paths.

### Existing behavior and data compatibility

Specs 124–126 supply runtime scheduling, standalone launch, scene authoring, Score transfer and shared AudioClip editing. Use a constant effective tempo and the [project playback format](../129-shared-score-clips-playback/contracts/engine.md). Stereo at 44.1 or 48 kHz with 64-frame blocks remains the benchmark configuration. Existing projects, Clips settings, Blue Live Sets, ordinary Score playback, saved AudioClips and standalone exports use their current formats. This feature requires no project migration. [Standalone launch behavior](../125-clips-scene-authoring/spec.md) · [AudioClip playback](../126-audio-clip-tempo-sync/contracts/playback.md)

### Key entities

- A **Track stop** targets one root Score Track in a running Clips performance. A scoped stop can wait on a boundary and can be cancelled while waiting.
- A **sounding clip instance** is one performed launch of a stored bin. Its entry phase, audible revision and cycle belong to the performance.
- A **scene indication** summarizes the originating rows of the clips sounding now. An **eligibility assessment** describes what can be checked before launch for the current target.

## Success Criteria

- **SC-001** With one-bar drums and four-bar bass, a Track Stop silences only drums on the selected boundary, including when both use the same instrument. The bass completes its four bars without a restart.
- **SC-002** Stop All leaves zero playing or pending bins at its boundary. After two silent bars, the next quantized launch starts on the running grid. A later full Transport Stop restores immediate first-launch behavior.
- **SC-003** For a stop cancellation just before and just after application, and a delayed preparation followed by Stop, the audible result and all open views agree. Zero superseded starts become audible.
- **SC-004** In all three launch modes, a one-bar and a four-bar clip show their independent phase. At the same reported audio position, grid and editor positions agree with reference audio timing within one supported control block. A one-shot ends once and a loop edit appears at its accepted wrap.
- **SC-005** A mixed two-row performance and a silent performance show the correct contributors. A keyboard-only user can identify queued, playing and stopping states and execute both scoped stops in either window.
- **SC-006** The six eligibility examples in Story 3 yield a reason or a playable assessment before launch. Checking again after a repair reports the current result. An unsupported scene produces no partial launch.
- **SC-007** Exercising controls, errors, opening/closing views and inspecting eligibility leaves saved project content, dirty state and history count unchanged. A project switch never displays or operates the preceding performance.

## Assumptions and scope

This increment improves the standalone Clips performance. Shared Score/Clips playback and Return to Score, recording or capture, new playable SoundObject families, launch overrides, controller mapping, and audition-from-cursor have separate design and acceptance requirements. Current keyboard shortcuts, clip editing and the Blue Live panel remain available. Release placement beyond the already qualified 3.1 fixes is a maintainer decision.
