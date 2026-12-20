# Blue Java helper

Maven builds a standalone distribution under `target/distribution/`. Keep
`blue-java.jar` beside its `pythonLib` directory. The shaded JAR includes
Clojure, Jython 2.7.4, Pomegranate, Jackson and JeroMQ. The same distribution
supplies Electron and the CLI.

## Licensing

Blue-owned Java source is EPL-2.0. The shaded JAR includes third-party
libraries and Python resources under separate terms. `blue/orchestra` and
`blue/pmask` retain GPL-2.0-or-later notices. The PyCrust introspection code
retains the wxWindows Library Licence 3.1. The distribution includes the
Java sources, Maven descriptor, Python sources, third-party notices and
applicable license texts. License files used during packaging come from
the repository's root `LICENSES/` directory.

## Commands

Use Java 17 or newer. From the repository root:

```bash
mvn -f packages/blue-java/pom.xml clean verify
```

`test` runs the helper's unit tests. `package` assembles the distribution,
and `verify` validates its complete inventory, bytes, notices and JAR.
The helper can build from an export containing just `packages/blue-java`
and the Java license inputs in root `LICENSES/`.

To build the helper for Electron development:

```bash
pnpm --filter @blue/java-runtime build
```

For packaging, Electron stages the distribution with `pnpm --filter @blue/app java:stage` before preflight checks.
The CLI build copies it directly into `dist/java`. Both consume the same
JAR, libraries, sources and notices.

## Runtime Surface

The helper currently supports these request methods:

- `runtime.health`
- `session.init`
- `clojure.eval`
- `clojure.evalScoreObject`
- `jython.importCheck`
- `jython.evalScript`
- `jython.evalScoreObject`
- `jython.evalObjectBuilder`
- `jython.evalInstrument`
- `jython.processNoteList`
- `clojure.reinitialize`
- `jython.reinitialize`
- `runtime.shutdown`

Electron main owns process lifecycle, Java probing, project-directory CWD setup, and ZeroMQ client serialization. `@blue/data` stays browser-safe and only consumes the abstract runtime contract.

## Jython Runtime Notes

- `session.init` initializes both Clojure and Jython state for the active project session and reports `jythonReady` without tearing down the Clojure side when packaged Python assets are unavailable.
- Jython evaluation supports generic scripts, score objects, Python ObjectBuilder, PythonInstrument, and PythonProcessor note-list mutation using one persistent interpreter per project session.
- Electron main passes both the packaged `pythonLib` root and the user `pythonLib` root so Java Blue import ordering is preserved.
- Stable helper error codes for Jython are `JYTHON_LIBRARY_PATH_ERROR`, `JYTHON_IMPORT_ERROR`, `JYTHON_SYNTAX_ERROR`, and `JYTHON_EVALUATION_ERROR`.

## Native host transport

Use `java -jar blue-java.jar --stdio --parent-pid PID --auth-token TOKEN` for a private child process with no TCP endpoints. Pass the launching process ID to detect reparenting during startup. The helper watches its parent and halts if it exits during execution. Send one UTF-8 JSON request per LF using the existing envelope with a nonempty string ID and matching authToken. Each response uses the same framing. The 8 MiB limit excludes LF. Oversized frames and truncated requests terminate the connection. Close stdin between frames or send `runtime.shutdown` to finish. Drain stderr separately for JVM diagnostics and direct console writes. Run only trusted code since the helper has the user's privileges.
