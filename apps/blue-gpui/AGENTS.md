# GPUI desktop app

- Follow [session ownership](../../docs/modularization.md#rust-and-gpui-ownership) and the [visual checklist](../../DESIGN.md#gpui-ports). Record the pre-implementation baseline and any deliberate omissions in the change design.
- Use Electron as the primary reference over Java. Before porting a view, inspect its components, styles and theme definitions in `packages/blue-app/` and a screenshot of the running Electron view.
- Before delivery, compare rendered Electron and GPUI screenshots side by side at the same viewport width, display scale, app zoom, theme, project and interaction state. Check panel geometry, spacing, typography, colors, borders, icons and control states. Record the source revision, capture conditions, evidence and findings. Fix mismatches or give a specific reason for each intentional difference. Report missing comparisons as unverified.
- Treat the GPUI workbench as a consumer of the Rust document. Bind controls to real document projections. Use empty states and actionable diagnostics when data is unavailable. Never substitute sample data for a failed project.
- Address edits by stable document-local identity when multiple objects are available. Drafts belong to their target and revision. Verify selection changes, stale edits, discard, cancellation, failed saves and competing writes on disposable copies.
- Keep file replacement and engine lifetime in the desktop host. Invalidate or reconcile playback on committed edits, undo, redo and replacement. Release child processes, temporary files and subscriptions on close.
- Run `pnpm rust:ui:test` from the repository root and the formatting, Clippy and build checks in the GPUI README. Use headless tests for state and interaction. Run a manual workflow when changing visible behavior. Flag audible checks separately.

- Use rem-based sizing for new scalable controls, spacing and text. For pixel-only APIs, resolve geometry once for both paint and hit testing. Document intentionally fixed hairlines. Keep app zoom independent of local editors, timeline magnification and OS display scale. See [the zoom change](../../openspec/changes/add-app-zoom/design.md).
- Run `pnpm rust:licenses gpui` from the root when the graph changes. For bundled assets or packaging, verify [the actual notice files](../../LICENSING.md#rust-dependency-and-bundle-review).
- Maintain one application target, one checked-in app lockfile and a separate `target/`. Keep GPUI dependencies out of the portable Cargo workspace. See [the app guide](README.md) for build and playback checks.
