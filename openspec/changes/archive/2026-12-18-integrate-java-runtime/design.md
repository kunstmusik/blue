# Design

## Context

The Phase 7 readers already preserve the relevant XML. Java Blue `3ca3f40579c48a023299a68130d8ab6b9e950974` defines PythonObject, PythonInstrument, PythonProcessor and the Python proxy. Compare the existing Blue Java helper, project runtime traversal and live TypeScript async generation at `d88265794`, including ObjectBuilder migration to Machine. Keep all source and historical forms unchanged.

## Goals and limits

Reuse existing Jython and Clojure semantics for trusted projects on the Rust CLI and desktop. Portable code never opens Java or reads files. Keep ordinary verification independent of Java and run opt-in checks with synthetic projects and the actual rebuilt helper. No automatically loaded user libraries, project Maven dependency downloads, arbitrary command runner, new editing surfaces or release packaging changes.

## Decisions

- Add a private UTF-8 line transport in the existing Java helper using its dispatcher. Keep ZeroMQ mode unchanged. Keep guest output separate from the protocol and validate message size, ID, success and result shape. One child owns a fresh project session per compilation. Resolve paths before switching to the project directory, request no Maven dependencies, surface unsupported dependencies explicitly and preserve bounded failure details.
- Call the helper lazily from the native host. Java and QuickJS permissions remain separate. Use the existing script and audio protocol plus a typed, separately enabled processor request. Preserve preflight for hosts without this capability. Validate every returned note before consuming it. JS replay remains bounded and external execution stays with the caller.
- GPUI accepts explicit Java configuration for one opened project. Play snapshots committed data. Generate off the UI thread, show progress or errors and let Stop, edit, undo, redo, close and application shutdown cancel pending work. Only a current successful result may start Blue Engine. Never run scripts at open, save, edit or inventory time.

## Risks and review

Trusted Jython and Clojure can execute with user privileges. A separate process is not a sandbox. Bound requests, replies and wait times. Check cancellation while waiting for I/O. Tear down the helper after completion or failure and never retry a side effect. Avoid exposing helper protocols over a listening port.

The constitution and license review keeps BlueData canonical and GPL-3.0-or-later Rust separate from EPL-2.0 Java and its mixed-license JAR. Keep the existing Blue data MIT notice for adapted TypeScript behavior. Use only existing dependencies and synthetic fixtures. Preserve all notices and the existing distribution boundary. Java and helper assets are supplied by the user or the existing local build.
