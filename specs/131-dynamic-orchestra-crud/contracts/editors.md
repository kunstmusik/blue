# Editor, project and history contract

## Apply to Audio

Place a refresh icon with the accessible name **Apply to Audio** at the right edge of the Instrument Editor and Comments row. The tooltip includes **Cmd+Shift+Enter** on macOS and **Ctrl+Shift+Enter** on Windows/Linux. Show the control in every supported project Orchestra editor. Apply targets the selected Generic Instrument or BlueSynthBuilder Instrument body, including from Interface, Comments or a dependency tab. Use the project's installed globals, UDOs, tables and widget bindings. For fixed instruments, including JavaScript, Python and BlueX7, explain unavailability in the tooltip. This does not authorize changes to UDOs or global code. Use the same scope for the planned Track editor. Handle it in the owning window only, including a detached Orchestra. Respect IME composition, screen reader labels, focus, tab order, key repeat and editor completion popups. Do not intercept ordinary Return or Blue Live Evaluate. The Library editor shares components but cannot change a running project.

Settle pending text and close the typing gesture. Await the workbench patch queue or detached Track queue and confirm the canonical owner and current definition. Abort on a failed flush, selection change before submission or a closed sender. An accepted submission belongs to main and can finish after a panel closes. Source sent for compilation comes from main. Applying the selected source never includes another owner's draft.

| Runtime state | Meaning and action |
| --- | --- |
| Audio off | Edit normally. Starting audio uses the current project. Apply cannot open a device. |
| Inactive | Disabled, blank, absent or cleared. Identify an older sounding version if retirement is pending. |
| Current | New attacks use this version. The action is idle. |
| Edited | Keep project and accepted versions distinct. Offer Apply for a complete eligible body. |
| Preparing | Track the submitted and active versions separately. Suppress duplicate requests. A new edit can supersede it. |
| Failed | Preserve the accepted sound. Show one error toast with an Output action for details. Permit correction and retry. |
| Reopen audio | Keep incompatible dependency, capacity or playback details available on demand. Never silently restart. |

Keep activity and version state in the session snapshot. Do not insert a status strip, shortcut text or restart instructions below the tabs. Make feedback available without taking focus. Dismiss stale notifications when the target changes. Preserve accepted and authored versions for diagnostics, and do not expose private addresses.

## Typed preload boundary

- **Read** returns a complete document-scoped snapshot. **Subscribe** returns a disposer. Subscribe before reading, accept only increasing sequence for the bound document and audio generation and discard obsolete replies. Closing a window removes listeners.
- **Apply** accepts document, audio generation, owner kind and key, expected committed definition version and request correlation. Counter values crossing renderer IPC use canonical unsigned decimal strings for 64-bit fields. No orchestra text, filesystem paths or native handles from the renderer. Return accepted with correlation, unchanged, or refused with reason. Accepted means submitted.
- **Status** carries document, generation, monotonically increasing sequence, owner, authored and accepted labels, pending correlation, activity, state, structured reason and optional Output reference. Push terminal and reset states. Use main's canonical version check after settling history. Validate permitted workbench or detached sender and exact Track binding. Reject malformed, foreign and stale requests without mutation.

## Existing gestures and history

Preserve typed patches and approved direct structural imports. Capture the entry identity, direction, before/after state IDs and affected owners for commit, rollback, Undo and Redo. Reconcile after document acceptance. Never hold history ordering open during compilation.

| Gesture | Document and sound |
| --- | --- |
| Edit body | Existing grouped text history. Save, switching focus and launching preserve the sounding version. Explicit Apply closes grouping, causes no dirty change and records no new entry. |
| Rename, comments, selection, export | Keep ordinary metadata history where applicable. No source work. Existing compatible controls retain their live bindings. |
| Add, duplicate, paste, import, enable or replace | One semantic action such as **Add Instrument** or **Paste Instrument**. Auto-prepare only committed, complete eligible content. A blank or edited disabled body waits for Apply after enable. Cancelled import leaves no mutation. |
| Disable, cut, remove | Withdraw the target on acceptance. Keep active voices and their release routes. Include clipboard, automation references and mixer changes under existing ownership. |
| Change Instr ID | One **Renumber Instrument** action. Normalize and validate the complete update before changing Use, sorting or channel association. Restore the actual field and selection on conflict. Numeric aliases that collide fail live preflight. No rewrite of arbitrary text. |
| Track create, replace, edit or clear | Existing Track history actions and assignment rules. Preserve reference identity and Track order. Respect the same source Apply rule. |
| Undo or Redo | Restore project, references and dirty checkpoint first. Cancel obsolete preparations immediately. Automatically reconcile the accepted endpoint, or the eligible structural change if it was still pending. Never promote failed drafts. |

Example with distinct typing groups. A is audible. Type B, type C, Apply C, type D. Undo D leaves C sounding. Undo C displays B and restores sound A. Redo C restores sound C. Redo D changes text only. Associate Apply with the retained source edge even when unrelated edits intervened. If no edge survives, keep the current sound as the baseline. Undo of another owner never crosses that baseline. Replaying a reverted editor gesture restores its pre-gesture projection.

A new draft invalidates earlier unadopted Apply attempts. A change that won the native race is real history. Inspect it before reconciling the next intent. Automatic renumber, enable or duplication must never implicitly authorize previously unapplied body text. A duplicate of an unapplied source waits for its own Apply. Valid project edits declined for audio remain editable, saveable and undoable.

If Redo arrives while preparation is cancelling or Undo has already been claimed, queue the requested endpoint behind the in-flight work. Compare it with the applied endpoint when the receipt arrives. Skip a duplicate publication if the requested endpoint already sounds. Closing the session invalidates both attempts.
