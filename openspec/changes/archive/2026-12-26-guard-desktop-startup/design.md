## Context

At f75d6be4b, packages/blue-app/src/main/startup-lifecycle.ts rolls back completed stages and packages/blue-app/src/main/main.ts routes SIGINT and SIGTERM through terminal shutdown. GPUI uses explicit quit. The launch sequence waits on recovery prompts for documents but detaches Welcome and can leave an invisible process after a failed batch.

## Goals / Non-Goals

Keep healthy windows, preserve existing user Quit decisions and avoid starting saved listeners with no window. Do not infer consent to save or discard, sweep processes or files, change engine ownership or implement engine restart.

## Decisions

- Register cleanup before starting services. The first observed launch result with a surviving window enables saved controls once. A project opening settles its initial prompts before reporting that result. A failed Welcome is observed like any other failure. Continue the ordered document batch after an individual failure. Only when the whole batch fails and no window survives, invoke GPUI shutdown directly and exit with status 1. Normal AppKit termination would exit successfully before returning from the event loop.
- Reuse GPUI's bounded quit observers for recents, layout, preferences, recovery and render cancellation. Stop remote admission, invalidate the poll token and prevent a delayed credential result from restarting listeners. Join the retiring MCP worker off the UI thread.
- On macOS and Linux, use the existing locked signal-hook-registry and libc signal numbers. GPUI does not expose these events. The registry chains prior handlers and offers explicit registration cleanup. A raw signal binding would have to coordinate platform-specific dispositions. The higher-level signal-hook crate adds a new package for the same atomic flag. Keep the callback limited to a lock-free atomic store. Observe on the event loop and use an independent deadline for stalled shutdown. Disarm the macOS Dock veto only for terminal shutdown. Windows retains native GPUI shutdown. Unix signal registration is absent there because console control and session end require separate qualification.
- Preserve the existing normal last-window wait. A signal is terminal, like Electron, without implicit Save or Discard. Request platform quit so its GPUI observers cancel renders and drain within the shared 200 ms grace period. An independent watchdog checks for signals every 200 ms and forces exit after five seconds if the process stalls. Already published recovery copies survive. Pending drafts and work not yet snapshotted cannot be guaranteed on forced termination.

## Risks / Trade-offs

Explicit user Quit remains cancellable. A stuck UI or worker can exhaust the signal grace period. Unverified temporary files are left alone. Exercise signal delivery only in disposable child processes. Verify native window and platform integration separately from headless tests.

## UI scope

No visible change. Reuse the existing error reporting and quit paths. No controls, window appearance or interactive prompts change.

## Constitution and license review

Rechecked Principles III–VI before and after design. Original GPL-3.0-or-later desktop code, no copied source or assets. Unix now directly uses existing locked [signal-hook-registry 1.4.9](https://crates.io/crates/signal-hook-registry/1.4.9) and [libc 0.2.191](https://crates.io/crates/libc/0.2.191), both MIT OR Apache-2.0, compatible with the desktop under MIT. Preserve copyright and permission notices in distribution. Both already appear in the GPUI inventory. No new packages, system libraries, Node requirements, helpers, build or packaging dependencies.
