## Context

Electron live Mixer playback integration tests distinguish current project time from audio elapsed time. The ordinary desktop gain workflow binds its controls to a Score pass. A shared launcher can park and resume at a different time.

## Decisions

Admit the single Master Post gain only for an explicit paste or eligible Redo while the matching shared routing companion is settled. Check both the proposed and previously confirmed clock domains before delivery. Keep ordinary and shared control authority separate. Undo must retire the exact current owner. Reject unconfirmed, superseded and unsupported transitions. Keep the last confirmed mix on refusal and use the existing deferred-change indication. Do not enable manual handback or general control edits for a shared gain.

## Risks and verification

A stale completion could affect another project or run. Distinguish queued, in-flight, rejected and accepted proposals. Exercise identity, history, unsupported profiles and a held voice across paste, Undo and Redo. Use opt-in null audio only. Keep pause, park and relaunch evidence scoped to the layer exercised. Roll back by restoring the desktop admission guard while leaving existing host protections in place.

## UI scope

No visible change. Existing Mixer paste, standard history and playback status apply. Compare Electron behavior at the transport and Mixer integration boundaries.

## Constitution and license review

Original Rust under existing licenses. Reuse local test fixtures, no new dependencies, Node runtime, external material or device access.

## Receipt checks after review

The gate-only model can describe an enabled shared writer without returning a publishable automation lane. Bind its clock and image to the original pass. Restore a previously confirmed image using a comparison in queue order. Verify against current switches even when Solo masks their effect. Keep safety closures when adoption failed. A change of epoch or routing instance invalidates requests and replies before publication of any recorded state.
