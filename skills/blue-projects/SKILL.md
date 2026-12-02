---
name: blue-projects
description: Work with Blue Csound compositions in the desktop app or on disk. Use for inspecting, editing, playing, or rendering the active project through Blue MCP, or inspecting, editing, validating, or compiling saved .blue files with Blue Data and Blue CLI.
license: GPL-3.0-or-later
---

# Blue Projects

## Choose a workflow

- **Active project in Blue** — Use the Blue MCP tools exposed by the client. Start with `get_project_summary` to identify the active project and its current state, including unsaved changes.
- **Saved `.blue` file** — Use `@kunstmusik/blue-data` for inspection, diagnostics, and targeted edits without executing project code. Use `@kunstmusik/blue-cli` to compile to a `.csd` file. These workflows work without Blue running or MCP configured.
- **Blocked live request** — Report the blocker. If the client supports local MCP but has no Blue connection, point the user to the setup guide. If Blue reports no active project, ask the user to open one. Offer the saved-file workflow when it can satisfy the request, and switch only if the user agrees. The saved file may omit unsaved changes.

## Active project through Blue MCP

- Discover the tools available in the current session. Use `get_instrument` or `list_score_objects` for details and `generate_csd` for observation-only disk-profile CSD generation. If Blue reports `EXECUTION_REQUIRED`, explain the limit. Compiling the saved file with the CLI is a separate action that can execute project code.
- For a requested live edit, playback, or WAV render, use the corresponding tool with the current document receipt as `expected`. Use a score-object locator obtained with that same receipt. On `CONFLICT`, reread the active project and verify the target and intended change before retrying. Report when the target or intent needs clarification.
- If a requested write is blocked by read-only access, explain how to select **Read-write** in **Settings → MCP** and click **Apply**. Rediscover the tools after the user changes access. Blue may also ask for approval for playback or rendering. Live edits appear in Blue's undo history. Verify the edit in the active project and tell the user to save in Blue to persist it.

See the [Blue MCP setup guide](https://kunstmusik.github.io/blue/mcp/) for client configuration and troubleshooting.

## Offline prerequisites

- **Compatible npm packages**: `@kunstmusik/blue-data@0.1.0-beta.1` and `@kunstmusik/blue-cli@0.1.0-beta.1`.
- **Node.js `>=22`**: Required for both packages. `@kunstmusik/blue-data` supports native ESM and CommonJS with shared `BlueData` identity and TypeScript `NodeNext` declarations (plus portable ESM for browser bundlers). `@kunstmusik/blue-cli` targets macOS `arm64`, Windows `x64`, and Linux `x64` (if `pnpm` prompts to approve native build scripts for `zeromq`, run `pnpm approve-builds`).
- **Java `>=17` (only for Java-backed projects)**: Needed only when compiling projects that use `ClojureObject`, `PythonObject`, Python or Clojure `ObjectBuilder`, `PythonInstrument`, or `PythonProcessor`. `@kunstmusik/blue-cli` bundles the Java helper (`blue-java.jar`) and Jython `pythonLib`, resolving `JAVA_HOME/bin/java` (`java.exe` on Windows) when `JAVA_HOME` is set or `java` from `PATH`. Plain `.blue` projects and JavaScript-only objects (`JavaScriptObject`, JavaScript `ObjectBuilder` executed via bundled QuickJS WASM) do **not** require Java.
- **Csound 7 (separate, optional)**: Needed only when rendering a generated `.csd` file to audio or playing it in realtime (`csound project.csd`). Inspecting, editing, and compiling `.blue` files to `.csd` text do not require Csound.

## Security Warning: Compilation Executes Project Code

> **Warning:** Compiling a `.blue` project can execute project-embedded scripts and host shell commands. For untrusted or unfamiliar `.blue` files, inspect the XML safely with `@kunstmusik/blue-data` (`readProjectXml`) first before compiling.

During compilation, `@kunstmusik/blue-cli` can execute:

- **On-load scripts**: `JavaScriptObject`, `PythonObject`, or `ClojureObject` objects marked for on-load evaluation.
- **Score generators**: JavaScript (`JavaScriptObject`, JS `ObjectBuilder`), Python/Jython (`PythonObject`, Python `ObjectBuilder`), and Clojure (`ClojureObject`, Clojure `ObjectBuilder`).
- **Python instruments and note processors**: `PythonInstrument` and `PythonProcessor`.
- **External score commands**: `External` and external `ObjectBuilder` objects run in the host shell (`powershell.exe` on Windows, default shell on macOS/Linux) with the working directory set to the `.blue` project directory.
- **Clojure library dependencies**: Dependencies declared in project `pluginData` resolve on demand and may access the network if not already cached.

Loading, validating, and serializing `.blue` XML with `readProjectXml()` and `project.saveToString()` in `@kunstmusik/blue-data` never execute project scripts, Java, or external commands.

## Workflow 1: Inspect, Edit, Save, and Reload (`@kunstmusik/blue-data`)

Install the matching package version in a Node.js `>=22` consumer project:

```bash
npm install --save-exact @kunstmusik/blue-data@0.1.0-beta.1
```

Follow these source-preservation and verification steps:

1. **Inspect and surface diagnostics**: Read the source `.blue` file and load it with `readProjectXml(xml, { kind: 'project', label, nativePath })`. Surface all entries in `report.diagnostics` (`severity`, `code`, `path`, `message`, `recovery`). If `!report.ok`, exit nonzero without writing any output file.
2. **Edit and save to a separate sibling file**: Update the `BlueData` instance (`report.value`) and write `project.saveToString()` to a separate sibling file (for example, `project-edited.blue`). Reject same-file or linked output paths so the source `.blue` remains untouched.
3. **Reload to verify**: Load `project-edited.blue` back through `readProjectXml()`, confirm `reloaded.ok === true` and check diagnostics (expect zero load errors or warnings on canonical output), and verify both the updated field and preserved project content.

See [Node and CLI walkthrough reference](references/node.md) for runnable ESM and CommonJS recipes, and [Minimal sample Blue project](assets/example.blue) for an asset-free fixture.

## Workflow 2: Compile `.blue` to `.csd` (`@kunstmusik/blue-cli`)

Invoke on demand with `npx` or via an installed `blue-cli` binary:

```bash
npx @kunstmusik/blue-cli@0.1.0-beta.1 compile -p project.blue -o project.csd
```

Or when `@kunstmusik/blue-cli@0.1.0-beta.1` is installed locally or globally:

```bash
blue-cli compile -p project.blue -o project.csd
```

### Compilation Modes

- **Default (disk render)**: Omit mode flags to emit a disk-render CSD (`toDiskCSDAsync`).
- **Realtime (`--realtime`)**: Emit a realtime-playback CSD (`toCSDAsync`).
- **Blue Live (`--bluelive`)**: Emit a Blue Live performance CSD (`toBlueLiveCSDAsync`).
- `--realtime` and `--bluelive` are mutually exclusive; combining them exits nonzero immediately.

### Host Resource Resolution

During compilation, `blue-cli` inspects `AudioClip` audio headers relative to the `.blue` project directory (when mixer panning is enabled), resolves `TuningProcessor` `.scl` scale files from absolute paths or `~/.blue/scl/<filename>`, and loads optional user Python modules from `~/.blue/pythonLib`.

### Output Protection & CSD Verification

- **Separate `-o` output path**: Always write the `.csd` to a separate `-o` / `--output` path (such as `project.csd`). `blue-cli` rejects any `-o` path that resolves to the source `.blue` file directly or via a hard link or symbolic link.
- **Failures preserve existing files**: Loading, resource resolution, script/Java evaluation, and CSD generation finish in memory before creating directories or writing `-o`. Any failure exits nonzero (`1`) with diagnostics on `stderr`, leaving both the source `.blue` and any existing `-o` file untouched.
- **Verify the emitted CSD**: Confirm `blue-cli` exits `0` (`Wrote <resolved-output> (<mode>, <bytes> bytes)`) and inspect the emitted `.csd` to verify it contains `<CsoundSynthesizer>`, `<CsInstruments>`, and `<CsScore>` (along with any expected instrument, score, or mode markers).
- **Render audio separately (optional)**: `blue-cli` emits `.csd` text only. Pass the verified `.csd` to Csound 7 (`csound project.csd`) when rendering audio.

## Local References & License

- [Node and CLI walkthrough reference](references/node.md)
- [Minimal sample Blue project](assets/example.blue)
- [License (GPL-3.0-or-later)](LICENSE)
