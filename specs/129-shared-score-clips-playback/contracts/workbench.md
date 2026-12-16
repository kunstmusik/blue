# Project audio, settings and workbench

## Ownership and user commands

| User action | Main-process contract | Observable result |
| --- | --- | --- |
| Audio On / Off | Activate only the active document. Explicit Off retires the current generation and suppresses automatic reopening of that document until On or a new explicit playback request. | On in Always On prepares quietly. Off releases device and graph. The toolbar keeps its controls in place while shared audio is unavailable. A failed audio action shows a short notification whose **Show details** command opens **Output → Project Messages**. Merely opening the Score or Clips panel never launches music. |
| Project Audio Mode | Right-click the Power button or select the mode in Settings and Apply. Main settings validate and atomically persist `renderOnPlay` or `alwaysOn`. The playback coordinator applies the mode at the next safe stop or activation. | Enter and Space on Power toggle audio. Escape dismisses the open context menu. Display pending and effective values when they differ. A failed save keeps the previous preference. A Settings save with no explicit mode edit preserves a more recent toolbar selection. |
| Score Play / Transport Stop | Route toolbar, shortcuts, MCP and OSC through one owner. A deliberate Score Play while Clips runs joins at its beat. Stop ends the shared transport. Reserve child teardown for cold last-use, Audio Off, replacement or failure. | Play from stopped uses the selected range. A parked engine does not make the Score UI report playing. |
| Launch / Stop / Return | Capture document, audio generation, transport-run token, Track IDs and revision. For a rolling clock reserve the intended crossing immediately, then prepare media and complete that reservation. An expired or unready reservation rejects the group and preserves the current sources. Subscribe before hydration, checking sequence and ownership after every await. | Show current source until an applied receipt. Display target and boundary while queued, and the reason on failure. Older popout or main-window responses cannot undo newer state. |
| Scope of stops | Track Stop on a rolling Score-only Track switches that Track to Clips stopped. A scene Stop acts the same. With a stopped transport Track Stop is idle. Stop All Clips targets launcher-owned/pending work and preserves Follow Score Tracks. A direct sounding-bin Stop remains immediate. | Follow Score, Playing Clip and Clips stopped are distinct even when silent. Return All targets overridden Tracks and outstanding overrides at request time. Returning a Track already following Score clears any pending override and otherwise has no audible effect. |
| Project replacement, Save As and legacy playback | Validate document and engine generation. Opening or saving a project uses the application-wide audio mode. An explicit exclusive legacy operation may use a parked device after coordinated handoff. Release it before rearming Always On. | One audible project graph at a time. A running shared performance survives a refused legacy start. Blue Live retains its manual, Sets, MIDI and All Notes Off behavior on its existing exclusive path. Offline file rendering uses its existing isolated worker. |

The mixer follows the active audio session. In Always On, Transport Stop keeps the meters live for effect tails. When shared audio closes, including after the last use in Render on Play or on Audio Off, every strip clears its bars, peak markers and overload indicators and returns its readout to `-inf`. Only the session that owns the meters may update or clear them.

A committed edit that requires recompilation, such as inserting a mixer effect, stays in project history and takes effect the next time project audio opens. Current clips continue through the compiled chain. The edit itself is silent in the UI. If a requested action requires the edited Score, explain how to reopen audio. Report actual preparation and engine failures through the existing error feedback.

Main owns policy and device arbitration. `ProgramSettingsStore` persists the global mode in Electron userData. A historical settings file retains its valid global mode and drops path-specific overrides. A missing or malformed mode uses Render on Play, with a diagnostic for malformed values. Project documents and history carry no audio mode preference. Use native paths for filesystem/process calls and convert verified asset paths only at the Csound string boundary.

The typed preload accepts serializable requests and exposes one read/subscribe projection to both workbench windows. Include active project identity, session generation, transport-run token, monotonically increasing publication sequence, effective/desired policy, readiness, transport, Score participation, per-Track applied/pending source, last command result and actionable diagnostics. Controls must have accessible names, visible text/state beyond color and correct focus/dismissal in the hosting document. Renderers may animate between authoritative observations. They cannot declare an action applied, start a second engine, or submit for a different project.

The shared transport owns the Score playhead beat while playing, paused or draining. Score uses the
applied beat directly and the toolbar formats it through the project tempo map. A newer stopped,
completed, failed or unavailable status clears shared position authority. The renderer ignores older
snapshots and releases its legacy display timer when its last active clock consumer leaves. A
transport control failure is shown only while its document, generation and run still own playback.

Clips uses the authoritative Shared status for applied and pending Track sources in both windows.
The native clip phase drives the progress bar. It holds the last confirmed position during a pause
or a gap in timing observations. The Clips grid retains its geometry. Playback Check can show
setup diagnostics explicitly. A refused start or control gives the initiating view an actionable
message. A replaced Track intent, changed project revision or newer performance makes older
feedback ineligible. A retry uses the current shared project audio owner.

A cold start can be slow to generate. Show cancellable preparation before acquiring musical ownership, including during first Clips-first startup. Cancel, timeout, device failure or replacement cleans up candidate/lease resources exactly once. Concurrent first Play/Launch is serialized against the same startup. Detaching a panel only releases its subscriptions. Document closure or Audio Off invalidates pending work even when no panel is open.

## Score ruler clicks

ProjectHistory owns the render selection. Playback owns the disposable seek. This extends Java's ruler selection behavior (Blue `TimeBar.java` and `PlayheadDisplayPanel.java` at `3ca3f405`) with a seek in the current shared performance.

| State and event | Owner and result |
| --- | --- |
| Stopped, single click | The project store saves the start and clears the end. Playback remains stopped. |
| Playing or paused, single start edit | The renderer captures the active document, session, generation and run. It waits for acceptance of that patch, including an accepted no-op. A newer start or range gesture replaces the pending click. |
| Rejected, cancelled or replaced | Drop the click. A range drag, its cancellation and Undo or Redo produce no explicit click seek. |
| Accepted, same run | Main verifies the receipt revision and authored beat, waits for Score reconciliation, then seeks against the installed audio revision. Only this action may have observed an older audio revision while the edit was being installed. A newer seek or a changed document or run invalidates pending work. |
| Complete Csound Score or unsupported range reset | Keep playback rolling and the marker saved. Explain Stop followed by Play without replacing the active session. |

[Data ownership](../data-model.md) · [Engine contract](engine.md)
