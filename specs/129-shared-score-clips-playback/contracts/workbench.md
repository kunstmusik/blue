# Project audio, settings and workbench

## Ownership and user commands

| User action | Main-process contract | Observable result |
| --- | --- | --- |
| Set app default / set or clear override | Validate `renderOnPlay`, `alwaysOn` or removal of the project's override. Persist atomically through app settings. Reject unknown writes, normalize a malformed stored entry to inheritance with a diagnostic. Apply changes at the next safe stop or activation. | No project dirtiness or history. A failed save leaves the previous preference effective. Show desired/pending versus effective if they differ. |
| Audio On / Off | Activate only the active document. Explicit Off retires the current generation and suppresses automatic reopening of that document until On or a new explicit playback request. | On in Always On prepares quietly. Off releases device and graph. The toolbar keeps its controls in place while shared audio is unavailable. A failed audio action shows a short notification whose **Show details** command opens **Output → Project Messages**. Merely opening the Score or Clips panel never launches music. |
| Score Play / Transport Stop | Route toolbar, shortcuts, MCP and OSC through one owner. A deliberate Score Play while Clips runs joins at its beat. Stop ends the shared transport. Reserve child teardown for cold last-use, Audio Off, replacement or failure. | Play from stopped uses the selected range. A parked engine does not make the Score UI report playing. |
| Launch / Stop / Return | Capture document, audio generation, transport-run token, Track IDs and revision. For a rolling clock reserve the intended crossing immediately, then prepare media and complete that reservation. An expired or unready reservation rejects the group and preserves the current sources. Subscribe before hydration, checking sequence and ownership after every await. | Show current source until an applied receipt. Display target and boundary while queued, and the reason on failure. Older popout or main-window responses cannot undo newer state. |
| Scope of stops | Track Stop on a rolling Score-only Track switches that Track to Clips stopped. A scene Stop acts the same. With a stopped transport Track Stop is idle. Stop All Clips targets launcher-owned/pending work and preserves Follow Score Tracks. A direct sounding-bin Stop remains immediate. | Follow Score, Playing Clip and Clips stopped are distinct even when silent. Return All targets overridden Tracks and outstanding overrides at request time. Returning a Track already following Score clears any pending override and otherwise has no audible effect. |
| Project replacement, Save As and legacy playback | Validate document and engine generation. Successful Save As reads the destination path’s existing override or the app default. A failed Save As keeps the original. An explicit exclusive legacy operation may use a parked device after coordinated handoff. Release it before rearming Always On. | One audible project graph at a time. A running shared performance survives a refused legacy start. Blue Live retains its manual, Sets, MIDI and All Notes Off behavior on its existing exclusive path. Offline file rendering uses its existing isolated worker. |

The mixer follows the active audio session. In Always On, Transport Stop keeps the meters live for effect tails. When shared audio closes, including after the last use in Render on Play or on Audio Off, every strip clears its bars, peak markers and overload indicators and returns its readout to `-inf`. Only the session that owns the meters may update or clear them.

A committed edit that requires recompilation, such as inserting a mixer effect, stays in project history and takes effect the next time project audio opens. Current clips continue through the compiled chain. The edit itself is silent in the UI. If a requested action requires the edited Score, explain how to reopen audio. Report actual preparation and engine failures through the existing error feedback.

Main owns policy and device arbitration. Store the default and per-project path map in Electron userData with the existing `ProgramSettingsStore`. Canonicalize the saved path with `canonicalProjectPathIdentity`. A moved file uses any preference already stored at its new path, otherwise the app default. An unsaved document uses the default. A stale settings window cannot replace newer per-project overrides. Use native paths for filesystem/process calls and convert verified asset paths only at the Csound string boundary.

The typed preload accepts serializable requests and exposes one read/subscribe projection to both workbench windows. Include active project identity, session generation, transport-run token, monotonically increasing publication sequence, effective/desired policy, readiness, transport, Score participation, per-Track applied/pending source, last command result and actionable diagnostics. Controls must have accessible names, visible text/state beyond color and correct focus/dismissal in the hosting document. Renderers may animate between authoritative observations. They cannot declare an action applied, start a second engine, or submit for a different project.

The shared transport owns the Score playhead beat while playing, paused or draining. Score uses the
applied beat directly and the toolbar formats it through the project tempo map. A newer stopped,
completed, failed or unavailable status clears shared position authority. The renderer ignores older
snapshots and releases its legacy display timer when its last active clock consumer leaves. A
transport control failure is shown only while its document, generation and run still own playback.

Clips projects shared applied and pending Track sources from the same status in both windows.
Standalone instance IDs, pending stops and phase observations belong to a separate clock and are not
used for shared playback. The shared protocol supplies queued boundaries but has no active per-Clip
phase observation. Setup diagnostics are available through an explicit Playback Check when the
standalone route is in use. A shared control refusal is reported to the view that sent the request.

A failed first launch can carry a receipt confirming the stopped state and identifying the standalone route. The initiating view explains that another launch will play Clips separately and records the original reason in **Project Messages**. Only an explicit later launch takes the standalone route. A replaced Track intent, changed project revision, or resumed shared performance makes an older receipt ineligible for feedback. A standalone retry supersedes the pending notice for the same bin or scene across workbench views. Confirmed standalone playback of the requested bin also suppresses its late notice. An unrelated launch preserves independent notices, and a refused retry reports its own result.

A cold start can be slow to generate. Show cancellable preparation before acquiring musical ownership, including during first Clips-first startup. Cancel, timeout, device failure or replacement cleans up candidate/lease resources exactly once. Concurrent first Play/Launch is serialized against the same startup. Detaching a panel only releases its subscriptions. Document closure or Audio Off invalidates pending work even when no panel is open.

[Data ownership](../data-model.md) · [Engine contract](engine.md)
