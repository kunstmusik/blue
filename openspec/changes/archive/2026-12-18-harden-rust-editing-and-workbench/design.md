## Context

Review against `8a9571755` was checked at `9073705b5`. The desktop currently handles private restoration in public matches, synchronizes menus while drawing and may wait on a recent-file lock inside a UI action. Existing history tickets, publication checks, and stable identity stay authoritative.

## UI scope

No visible change. Preserve the existing Electron-matched palette, dimensions, key focus, panel layout and gestures. Use the existing [visual evidence](../../../specs/desktop-workbench/evidence.md) and `packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx` as references. Validate geometry, focus, control state and exact colors against the current workbench.

## Decisions

- The document owns semantic errors and opaque inverses. Keep public command matching exhaustive and preserve named-field validation, strict revision checks and exact JS diagnostics. The desktop maps failures to text at the presentation boundary. Reject undocumented positional arrays for text patches and edits, including when nested. A foreign undo record reports a different document before testing its local history state.
- The recent-list owner applies changes in memory immediately. A worker serializes publication, merges the latest disk contents under the interprocess lock and drains queued updates on normal shutdown within the GPUI quit grace period. Join on a background thread so a stalled writer cannot block other quit observers. If publication fails after reading the disk, keep that snapshot, reverse the failed removal and apply newer pending operations. Restrict failure prompts to the initiating view. Share same-directory staging while keeping overwrite, permissions, conflicts and directory creation under each caller's policy.
- Keep project publication synchronous in this change. It requires a separate saving state to preserve save-before-close, competing edits and cancellation. Keep disk work out of paint and recent lock waits out of UI actions.
- Move dock and menu synchronization to observed transitions. Keep role-specific subscriptions alive only as long as the owner. Check the current window content identity before applying a late prompt response, even when a detached view is still alive. Cache unchanged diagnostics and details, contain FFI unwinds and recover only disposable diagnostic data after poisoning.
- Keep palette and baseline rem conversion local to the desktop. Prefer ordinary module resolution and small shared gesture guards. Preserve authored project colors and fixed hairlines. Avoid speculative subsystems.

## Risks and verification

Exercise stale drafts, malformed envelopes, mixed-layer undo, no-ops, file conflicts, rapid recent updates, shutdown, focus changes, zoom, repeat playback and menu changes. Compare portable native and WASM results to live TypeScript. Preserve the independent desktop build. A committed intermediate edit survives publication failure. Eliminate obsolete source paths in live guidance.

## Constitution and license review

Checked the constitution before research and after design. Original work in existing GPL-3.0-or-later scopes, using existing dependencies and preserving component notices. No new assets, third-party code, runtime permissions or distribution changes. No serialization migrations.
