## Why

A project can list Clojure libraries. Electron downloads them when a script needs them. GPUI refuses every Clojure script in such a project. The project owner approved downloads by permission on 2026-12-23.

## What Changes

- Ask before the libraries of a project are downloaded, and name them.
- Load allowed libraries through the existing Blue Java helper before Clojure scripts run.
- Remember the answer for the same project and the same list, and let the user withdraw it.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: Clojure libraries in script sessions.
- `desktop-workbench`: Permission prompt and its settings.

## Impact

- `rust/crates/blue-host/src/java*`, `apps/blue-gpui/src/{project,settings}` and tests
- No C++, XML or dependency change to Blue. Downloads from Maven Central and Clojars after permission.
