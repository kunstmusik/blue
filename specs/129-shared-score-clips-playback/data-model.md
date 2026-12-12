# Data model

| State | Canonical owner and lifetime | Fields and relationship |
| --- | --- | --- |
| Composition and selection | Active project and its existing Score, Clips and project history | Stable Track/Clip IDs, instrument/library references, source media, selection, loop, event/audio mute mode, automation, realtime and disk settings. Playback reads an accepted revision. |
| Audio lifetime preference | Main-process userData settings | One application-wide choice for saved and unsaved projects. Load preserves a valid global choice and removes historical per-path entries. The active playback coordinator applies a pending choice at the next safe stop or activation. |
| Project audio session | Main coordinator, one active audible host | Active document ID, audio session ID, generation, desired/effective policy, active users, host state and actual device profile. The bridge owns the child process and transport connection. |
| Musical transport | Native shared session, projected by main | Transport run, monotonic stream frame, mapped beat, loop pass, range, Score participation and launcher activity. Stream time can advance with the playhead parked. A new transport run can start at a different beat in the same session. |
| Track source and owned voice | Native shared session, until retired | A session-local Track key maps to the document Track ID. Active source is Follow Score, Playing Clip or Clips stopped. A note activation identifies its sequencer, Track if any, revision, event and engine handle/generation. Releasing and sustaining voices have separate lifetimes. |
| Requested change and result | Main prepares and submits, native owns the effective outcome | Command/group identity, observed transport-run token, admission revision, grid and entry policy, targeted Tracks, reserved crossing, status, effective frame and applied content revision or reason. One pending row can coexist with a different applied source on that Track. |
| Reader entry | Portable descriptor plus main-owned prepared media lease | Stable media and edit revision, original/output time domains, authored start, half-open effective span, actual entry and remaining frames, channels, crop, gain, fade position, direction, rate/pitch/stretch and any time-dependent reader state. |
| Performance evidence | Bounded native receipts drained by main to a disposable verification artifact | Initial project/revision, seeds and relevant prior inputs, format/profile, ordered applied actions with frames and tie order, accepted content revisions and final capture window. The reference adapter resolves original media. Evidence is outside project history. |

## Validation rules

- **V1** The lifetime is `renderOnPlay` or `alwaysOn`. A missing default selects `renderOnPlay`.
- **V2** A Track key is positive and maps to one Track per session. Eligible Score material outside Tracks retains a distinct unscoped Score owner.
- **V3** Wire command IDs start at one. Frame zero is valid. Preserve 64-bit identities and frames across each boundary.
- **V4** Beats are finite. Each scheduled interval ends strictly after it starts.
- **V5** A group contains at most one change per Track. Only Playing Clip has an active Clip instance ID.
- **V6** A reader entry lies inside its half-open rendered span. Entry at the exclusive end produces no reader start.
- **V7** Only the current owner and expected revision can change playback. Each musical command carries the observed transport-run token. Exceeding any advertised bound rejects the complete request before publication.

## Transitions

| Event | Graph and transport | Track sources and evidence |
| --- | --- | --- |
| Open or enable audio | Render on Play stays idle. Enabled Always On prepares a quiet qualified graph, then parks it. | All Tracks initially Follow Score. Track-free Scores keep their embedded Csound score and have no Track sources. |
| First Score Play / first Clip launch | Start the cold graph or reuse the ready graph. Start the transport at the selected Score position or the standalone launch origin as appropriate. | Enable Score for Play. First Clip starts immediately with Score inactive. Join Score enables it at the existing beat. |
| Queue / cancel / supersede | Keep the transport and graph. | Display pending work alongside the audible source. Cancel or replace only the targeted pending members. Release unpublished leases. |
| Apply | Resolve the effective beat, pass and frame against the transport. | Retire departing handles, then dispatch incoming onsets. All surviving group members share the frame. Confirm after the completed block. |
| Seek / wrap | Seek cancels waiting work and reanchors Score. Wrap preserves pending work for its next crossing. | Keep running Clip phase and private input voices. Release only outgoing Score-owned voices and enter eligible Score material at the new position. |
| Transport Stop / explicit bounded end | End sequenced dispatch at the chosen boundary and retire the run token. Natural completion drains its defined tail. | Cancel requests and reset source overrides for a new run. Render on Play releases the device after its last use. Always On parks the tracked graph with its state and tails, or prepares a fresh performer for a Track-free Score. |
| End of Score content without an explicit upper bound | A Score-only run drains and ends. A participating launcher keeps the clock and its Track selections, including a silent grid after Stop All Clips. | Score material naturally falls silent. Running Clips and future requests continue on the same run. |
| Audio Off, replacement, fault or disconnect | Retire the generation, drain/release resources and discard old completions. | End status for that generation. A new run gets new ownership. A terminal fault records the first failed frame when known. |

An existing project edit or Undo updates canonical content first, then offers a new revision. The command's expected revision fences admission. If an edit is accepted after Return is queued, resolve its target against the newest accepted Score revision and recheck resources at the same reserved crossing. Reject the entire still-pending group if that revision is not ready. A valid edit to a masked Track becomes audible on Return. Undoing a deletion restores the authored item and leaves its prior performance retired. No new project history entry is introduced by a launch, Return, lifetime selection or status observation.
