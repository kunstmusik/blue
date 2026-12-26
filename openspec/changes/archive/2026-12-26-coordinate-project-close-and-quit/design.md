## Electron UI reference

At 96437dd9d, `packages/blue-app/src/main/main.ts` uses chooseProjectSaveDecision with “Save changes before proceeding?”, filename or unsaved detail, Save, Don't Save and Cancel. Save is the default. The platform prompt supplies geometry, icons, fonts, scale, button placement and theme. Use the existing Welcome view. Intentionally order GPUI window.prompt buttons as Cancel, Don't Save, Save, following the Track editor. AppKit initially focuses the last non-cancel button for Space. This makes Space save and leaves Return and Escape safe without giving the destructive action initial focus. No new app typography or controls. Source baseline only. Matched native captures of a dirty project at Actual Size on macOS and physical keyboard and focus checks remain unverified.

## Decisions

- Workbench owns close intent across a project decision and optional Save As picker. ProjectEditor retains its prompt nonce, revision and buffer snapshot. Check the current document root, modal state and competing drafts after each wait. Reject invalid drafts before closing. Reuse project commands, history and synchronous ProjectFile conflict handling. A failed write can leave committed dirty history.
- One application Quit pass visits main project roots individually and focuses each owner. Detached frames remain under parent lifecycle. Only a successful project transition advances the pass. Release its lease when cancelled, stale or rejected. Resolved windows stay closed. Standalone source and preferences retain their existing safeguards.
- File → Close Project reuses the last project window for Welcome and clears its document path. Retire project resources and recovery before replacement. Close Window and Quit retain last-window worker shutdown. No change to rendering, engine grants or recovery discovery.

## Constitution and license review

Original GPL-3.0-or-later desktop work based on Electron behavior. No copied code, new runtime, build or packaging dependencies, Node helpers, assets, notices or inventory changes. Existing GPUI prompt and window APIs serve macOS, Linux and Windows without new platform bindings. Check simulated cancellation, save failure, focus ownership and stale completion. Physical desktop verification is separate. Review confirmed unchanged portable XML, host grants and publication boundaries.
