# Feature Specification: Dynamic mixer routing

**Spec 132** · **Branch** `codex/clip-launcher` · **Created** 2026-12-12 · **Status** Implementation closed, stable qualification pending · **Target** Blue 3.0.0

**Input** Build and change mixer routes while Score and Clips keep playing. A composer should be able to add a Room return, insert ReverbSC and send two instruments to it without cycling Project Audio.

## Engine baseline

Use the running double-precision Csound 7 engine and negotiate routing independently of live instrument replacement. Respect actual device, buffer, channel, reader and processor capabilities. Neither a minor version nor the benchmark rates, stereo fixture or power-of-two block size determines eligibility. Preserve multichannel output, direct output with the mixer off and existing playback on peers without routing.

Development and packaged builds use routing when the matching capability and
session readiness are confirmed. Implementation is closed with [automated
playback, render and packaged evidence](quickstart.md#implementation-closeout).
The [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md) tracks native desktop and physical
audio qualification.

An Apply may reuse installed globals, tables, UDOs and BSB bindings. Routing must preserve that installed environment, including retained voices and named writers. A change requiring fresh dependencies stays pending without blocking compatible routing. Csound remains responsible for compiling DSP. Blue checks the graph and its bindings.

## User Scenarios & Testing

### User Story 1 - Build a reverb return while listening (Priority P1)

A composer hears a dry lead and drums on a loop. They want to try a shared room sound without losing the phrase. This is the smallest useful workflow that requires both new destinations and new Sends.

**Independent test** Begin with two dry Orchestra strips feeding Master, no subchannels and no Sends. Loop the Score, add Room, insert a wet ReverbSC on Room and add one Post Send per instrument. Vary each amount independently, Apply a supported lead edit, launch a clip and Return to Score. Undo and redo the routing steps.

**Acceptance scenarios**

1. **Given** the loop is playing, **when** Room is created, **then** it has working Pre and Post chains, controls, a meter and a Master output. An empty return adds no signal. A compatible insert accepts new input as soon as its route is ready.
2. **Given** Add Send is open, **when** the composer selects Room, **then** the first audible destination is Room. Master requires an explicit choice. Cancelling creates no Send or history step.
3. **Given** the two Sends, **when** one is set to zero or disabled, **then** only the other feeds new audio to Room, both dry paths remain intact and existing reverberation decays. Bringing the first back restores its contribution once.
4. **Given** Room has an audible tail, **when** instrument edits, launches, Return or loop wraps occur, **then** the same reverb continues across the change and held notes finish normally. Reversing edits restores the corresponding audible mix and saved state.

### User Story 2 - Change taps and outputs (Priority P1)

A composer wants a headphone-style Pre mix or a group output in place of a parallel Send. The difference determines which signal listeners hear and whether it is doubled.

**Independent test** Open a saved project with distinguishable sources, two returns and a gain effect. Move a Send across the effect, then across the fader. Change its target. Remove it and change the source output from Master to a return. Repeat on a Track with its own instrument.

**Acceptance scenarios**

1. **Given** one Send, **when** it moves before or after a gain change, **then** it taps exactly that point. A Pre tap is independent of subsequent fader changes. A Post tap follows them. A copied Send has independent controls.
2. **Given** a ringing return, **when** a Send changes destination or is deleted, **then** new input switches once and the old processor keeps its state. Changing an output replaces the main path. Any separate Sends remain.
3. **Given** a visible mixer and active automation, **when** a route changes, **then** mute, solo, levels, pan where available, automation and meters follow the intended strips. Undo and Redo restore destinations, amount, bypass and ordering.

### User Story 3 - Chain returns without feedback (Priority P2)

A composer routes a delay through a reverb and changes the order. This requires every contributor to reach the destination in time, even when strips appear in a different order.

**Independent test** Open two populated returns, connect the later strip to the earlier one, compare with a fresh render and try to create a loop through an output and a Send.

**Acceptance scenarios**

1. **Given** two returns feeding Master, **when** one feeds the other by Send or output, **then** the downstream effect receives the complete signal on time, with no new delay, loss or duplicate path.
2. **Given** a self-route, an indirect cycle, ambiguous target or invalid destination, **when** requested through any mixer action, **then** Blue prevents the edit and explains why. The project, playback and history stay unchanged. A disabled or zero-amount Send cannot conceal a cycle.
3. **Given** a valid route would exceed the live mixer's capacity, **when** the edit is saved in the project, **then** Blue identifies the pending change and keeps the previous mix sounding. Undoing it clears the warning.

### User Story 4 - Rename and remove returns (Priority P2)

A composer cleans up the mix while listening. Renaming preserves the current mix. Removing a bus transitions to the updated routing over 10 ms. This completes the lifecycle for existing projects and new returns.

**Independent test** Rename a bus with incoming outputs and Sends, remove it during a long echo, Undo while the mix transitions, then repeat after the transition. Reuse its name for a different bus.

**Acceptance scenarios**

1. **Given** multiple references, **when** a bus is renamed, **then** Mixer references and labels follow it together. Its controls, meter and sound continue. A conflicting name is rejected.
2. **Given** a removed bus, **when** removal becomes audible, **then** each incoming output and Send is redirected to Master as in the saved mix. Blue removes the bus from the processing schedule at the same boundary and smooths the Master output step over 10 ms. Surviving returns keep their state.
3. **Given** a bus was removed, **when** Undo restores it, **then** its authored references and settings return with fresh processing state. A newly created bus sharing its name has its own processing and meter identity.

### Edge Cases

- Launch, Return, Apply, a loop wrap or a held release can coincide with a routing change. Each must retain its timing. Changing a route never applies draft instrument text.
- If Add, insert, Send, Undo and Redo arrive faster than preparation, an obsolete result must neither sound nor replace newer feedback. Changes to unrelated controls remain possible.
- A directly named destination in authored instrument code may prevent live rename or deletion. Preserve the code, explain the dependency and keep the last working routes. Never silently redirect that code.
- Audio Off, project replacement, failure or window closure must not deliver a late result to another project. Editing with audio off opens no device. Paused and parked sessions use the latest accepted routing on resumption.

## Requirements

### Functional Requirements

- **FR-001** Support the four stories on eligible mixer-enabled projects in Always On and Render on Play, for Score alone, Clips alone and shared playback. Preserve ordinary playback, independent Blue Live and editing with older engines.
- **FR-002** Support empty and populated subchannels, supported existing and newly inserted effects, and independent Sends on Orchestra, Track and subchannel strips. Preserve the normal direct path, ordered Pre/Post taps, enabled state and amounts from 0 through 1.
- **FR-003** Support adding, moving, copying, retargeting and removing Sends and changing non-Master outputs to Master or a valid subchannel. Respect every valid nested route within the available live capacity regardless of display order. Master remains the final destination.
- **FR-004** Enforce unique, unambiguous bus names (including names that would address the same audio destination) and valid destinations. Prevent cycles including self-routes through any combination of outputs and Sends. Check the complete proposed mix before accepting it.
- **FR-005** Make a ready edit audible together at the first eligible audio block. Preserve transport, held voices, unaffected processors, ordered signal addition and all scheduled changes. Moves, destination changes, removing or disabling an enabled Send and return removal apply one 10 ms output transition. Adding or enabling a Send opens its gate over 5 ms. Avoid automatic restart, silent gaps and doubled transitions.
- **FR-006** Preserve identity through moves and renames. Copy Sends across workbench windows. A duplicate or pasted Send has independent controls and starts at the stored amount with its curve inactive until assigned to a lane. Keep faders, pan, Send controls, automation, mute, solo and metering associated with the correct audible strip in main and detached Mixers. Never display another strip's signal on a pending new bus. Changing clip state updates the meter’s accessible label. Wide layouts use bounded meter storage without creating Csound control channels for every reserved return lane.
- **FR-007** Rename all Mixer references together. On removal use Story 4's Master fallback and preserve separate paths and amounts. Retire the removed return at the adopted boundary and apply the [10 ms transition](../130-live-mixer-effects/data-model.md). Restore its authored content with fresh state on Undo. Surviving returns keep their natural tails.
- **FR-008** Give every durable gesture one meaningful Undo step. Restore settings, order, references, saved/modified state and corresponding sound on Undo and Redo. Cancelled previews restore the current committed value. An external amount edit supersedes a drag without committing the stale draft. Only a primary button with successful pointer capture starts a drag. Moving time never rewinds.
- **FR-009** Distinguish invalid edits from valid project changes that cannot sound yet. For the latter keep the edit, identify the affected route and reason, and offer recovery through correction, Undo or explicit audio restart. Preserve the last confirmed mix and independent supported edits. Clear feedback on recovery.
- **FR-010** Preserve keyboard access, focus and accessible feedback. Do not interrupt normal edits with prompts. Discard obsolete work and release temporary resources on supersession, retirement or session end.
- **FR-011** Save and ordinary Disk Render use the authored mix. Replaying the same deterministic performance with its timed changes in one independent disk render must reproduce every output sample, including all tails.

### Existing Behavior & Data Compatibility

[Java Blue Mixer](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/mixer) and the [Blue mixer manual](../../docs/manual/mixer.qmd) define saved routing, order and controls. The new behavior lets supported edits sound during performance. Keep existing project, standalone effect, Library, clipboard and BlueShare formats, defaults, validation and safe failure on invalid input. No migration or new persistent settings. The project owns the authored mix and its history. The running session owns pending changes, current sound, meters and edit transitions. These never enter a saved project. Loading an unsupported live configuration preserves the authored content.

### Key Entities

- **Strip** — a source, subchannel or Master with its ordered processing, controls and meter.
- **Route** — the main output or a Send with a tap position, destination, amount and enabled state.
- **Audible mix** — the last fully accepted routing and processing heard in a session.
- **Output transition** — a 10 ms correction that smooths the Master output step at a routing edit.

## Success Criteria

### Measurable Outcomes

- **SC-001** Complete the Room workflow and all four independent tests without cycling Project Audio. Across 100 routing edits and reversals per tested playback combination, observe zero unintended stops, missed or doubled attacks, partial changes or misdirected controls.
- **SC-002** Every deterministic channel matches the independent performance render sample for sample, from the first frame through silence after the final tail. Deliberately changing tap position, switch time, summation order or transition gain must cause a detectable difference.
- **SC-003** Every tested gesture, Undo, Redo, cancellation and save/reopen restores the expected mix and modified status. Each rejected or superseded edit produces zero unintended audible changes. Complete each story by keyboard in both window arrangements.
- **SC-004** Preserve the [48-insert mixer budget](../130-live-mixer-effects/spec.md) of at most two additional percentage points of one performing core at 48 kHz and 64 frames per block. On controlled packaged macOS, Windows and Linux desktops meet every output callback deadline with zero inserted, missing or repeated buffers during the Room workflow with two sources, 48 inserts, a release and repeating notes or clip. Use the [matched device protocol](../131-dynamic-orchestra-crud/contracts/parity.md#opt-in-device-runs) at 44.1 and 48 kHz, 512 frames and the smallest supported buffer, one warmup and eight alternating baseline/edit pairs. Retain cold starts, machine and build details, power/display conditions, raw timestamps, audio, CPU and all failed trials. Missing or unhealthy setups are inconclusive.

### Verification status

See the [SC-001 through SC-004 evidence](quickstart.md#routing-verification) and
[stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md).
The routing and history checks cover all four stories. The verification record
includes automated returns, Send curve edits and release through the full audio tail,
and a simultaneous Apply and routing edit.
Packaged keyboard automation passed in both engine modes with docked and
detached Mixers on macOS and Linux. Release qualification still needs native
input and accessibility checks, matched Windows and cross-platform candidate
verification, and controlled physical-device results.

## Assumptions

- Supported projects already qualify for shared playback and live inserts. Existing effect compatibility and channel layouts apply. Changes to device configuration, mixer enablement, channel widths, effect source and arbitrary instrument routing code remain separate.
- Converting recorded gestures into an arrangement belongs to later recording work. The performance comparison is a verification tool. Existing physical qualification obligations remain open until measured.
