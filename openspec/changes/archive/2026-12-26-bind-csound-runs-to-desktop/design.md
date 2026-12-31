## Context

At 72a2615e1, packages/blue-app/src/main/main.ts uses startup reconciliation and startup-lifecycle.ts rolls back completed stages. In the Rust desktop, a private managed server already watches its owner. The separate native one-shot path bypasses that monitor.

## Goals / Non-Goals

Keep the direct engine bound to the desktop even after a crash. Leave managed project, Blue Live and Clips server lifetimes, unrelated clients, snapshot recovery, staging policy and startup rollback unchanged. Do not sweep processes or claim ownership of plugin descendants.

## Decisions

Use a distinct `--csound-owner-pid` in blue-host’s shared one-shot command builder. Both prepared Track stretching and GPUI Performance::command (including fixed Score fallback and offline rendering) use that builder. Old engines accept and ignore server `--owner-pid` in this mode and will reject this new option. Require direct execution or an exec-preserving launcher. A wrapper introducing a different parent fails verification.

Reuse the engine's OwnerMonitor before loading Csound. Unlike an inherited pipe writer, a verified parent survives descriptor leaks to unrelated children. Stdin may already carry meter data. Cross-platform Rust child wrappers cannot watch a crashed Rust host from the existing C++ sidecar. Keep OS handles, validation and join in the existing adapter. Self-exit immediately on owner loss without calling Csound on another thread. Ordinary return joins the monitor. The parent alone publishes staged output after successful completion.

On macOS check direct parentage and use the existing process exit queue. On Linux compare process start identity and direct parentage instead of arming the managed server's thread-specific parent death signal. On Windows check the direct parent and creation ordering and retain a process handle. Reject unverifiable identities. Leave existing server signal handling and transport unchanged.

## Risks / Trade-offs

- Stale binaries fail closed. Ship the engine and desktop together and roll both back together.
- Owner loss may leave staged artifacts. This grants no cleanup authority.
- Qualify on macOS with silent disposable native fixtures, repeat on Linux and Windows where available. Distinguish hardware checks from process termination.

## UI scope

No visible change. This changes command arguments and native process lifetime only.

## Constitution and license review

Rechecked Principles IV–VI before and after design. Original Rust host and GPUI code remains GPL-3.0-or-later and original engine code remains MIT. No material copied across license scopes. No new runtime, build or packaging dependencies, Node requirements, services, notices or assets.
