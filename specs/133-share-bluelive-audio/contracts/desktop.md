# Desktop and preload contract

## Workbench

- Use the existing Project Audio power icon, mode menu and status publication. Show off, preparing, ready and failure distinctly. Announce automatic versus explicitly held audio. A click while off requests persistent power for this project. While preparing or on it requests Off. Right-click selects mode. Play and Launch can still start cold. Stopping automatic playback releases a cold-mode host once its active uses drain.
- For a whole-Score project offering Live-only preparation, label that state and provide a clear way to return to ordinary Play after turning Power off. Never claim that a parked stock session can hear input before it can perform.
- Keep Blue Live under Window → Editors. Keep Live Space, Live Code, configured input routing and All Notes Off. Remove the extra Blue Live engine switch, Recompile, Options tab and equivalent menu actions, accelerators, stale settings paths and instructions. Restore a previous Options selection to Live Space. No migration warning.
- Cmd/Ctrl+T and Cmd/Ctrl+Shift+T in Live Space retain selected and enabled triggering. Flush pending authored changes before generation. A restored Repeat setting is visibly disarmed until an explicit click. Offer one-click arm with the saved values. Power off cancels it without changing saved flags. While powered, validate tempo and interval, reserve the audio session, then commit any changed flag through guarded project history. A refused arm preserves saved settings, dirty state and Redo. Start the timer only if the committed setting and session are still current.
- Preserve keyboard access, focus and IME composition. Use one accessible status message per action. Show a concise failure with detail in Output, with no modal or repeated drag diagnostics. Explicit Evaluate uses existing Cmd/Ctrl+Enter extraction in Live Code, Global Orchestra and Global Score, including shared playback. Ordinary editor typing never evaluates code. Consume the Evaluate shortcut during composition or when extraction finds no code. In both cases keep the text and caret unchanged and submit nothing.

## Typed requests

Extend the shared Project Audio snapshot with explicit hold, input readiness by feature, current generation, applied target identities and Repeat arm. Use the existing serializable fence representation. Drop older sequences. Project the Live store from this snapshot. Never start an independent client.

| Request | Renderer supplies | Main resolves |
| --- | --- | --- |
| Power | Existing fenced on/off or mode command | Current project and lifetime, with one start barrier |
| Trigger or arm | Existing selected ID or enabled mode, revision, current fence, explicit arm intent | Canonical cells, current tempo, installed catalog and owner |
| MIDI or Virtual Keyboard | Source, channel, note, velocity, press ID, begin/end or disconnect | Existing mapping and target at attack, exact held voice on release |
| Evaluate | Fence, request ID, editor kind, source panel, original extracted text | Sender's document, current instance and orchestra or score path |
| Roll | Fence, editor target and revision, gesture ID, increasing sequence, begin/replace/end, row, optional grabbed index and selected companion indices | Actual roll, overlap, assignment, tuning, fields and private batch owner |
| Panic | Current project fence | Cancel all Blue-managed performance input including pending work |

Reject foreign senders, malformed envelopes, stale begins and unsupported operations without mutation. Do not accept renderer-provided native IDs, prepared score strings for gestures or channel pointers. End uses original owner identity even after document edits. Disconnect and teardown do not depend on a renderer sending End. Responses carry request identity, outcome and actionable diagnostic. A failed edit flush sends nothing. Never trim, analyze or rewrite Evaluate text after normal editor extraction.

Scope the Evaluate request counter to the sending window's main document using its process and frame routing IDs. Reload starts a new counter. Recheck the document before sending queued code through either engine path. Reject a duplicate or a request from a previous document.

The applied instrument list includes a managed Track until the engine accepts its withdrawal. At that point remove its startup entry, reject new MIDI attacks for that target and use the Piano Roll assignment on an empty Track. Preserve release of earlier attacks. Undo restores routing when the engine accepts the instrument again.

## Gesture details

Use pointer down on a header pitch, existing note body or Shift-draw. Resolve the actual grabbed note before selection changes. Only a real pitch change during the gesture retriggers. A draw continues to edit duration as today. Vertical motion can audition other rows without changing the initial drawn pitch. When pressing an already selected note, freeze the selected indices whose original time spans intersect it for a positive duration. Exclude the grabbed index from the companions. The main process validates unique indices and direct overlap, then shifts each companion by the grabbed note's clamped change in scale degrees (twelve per octave for MIDI). Start all voices together and release the private batch owner on replacement, end or disconnect. Ignore hover, pure selection boxes, scroll replay, resize, field edits and horizontal motion. Keep header keyboard activation accessible.

Pointer up, key up, Escape, blur, pointer cancellation, lost capture, invalidated editor, unmount, failure and Power off settle audio even with pending work. The existing gesture controller decides whether to commit or cancel the edit. Start/stop of a preview never decides history. A gesture begun cold stays silent until a fresh press.
