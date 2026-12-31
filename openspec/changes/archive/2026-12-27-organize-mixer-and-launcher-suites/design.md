## Context

The Phase 217 engineering review distinguished production ownership from test volume. The two original inline modules now contain most of the fixture and engine test logic in these files.

## Decisions

Compare full and ignored test names before and after. Keep module names, visibility and item relationships stable. Preserve the current child modules, and use further behavior-based groupings where they aid navigation. Use exclusive directory creation with a process-local sequence and collision retry. Test the collision branch independently of wall time. Make no performance claims.

## UI scope

No visible change. This is an internal maintenance pass with no application changes.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
