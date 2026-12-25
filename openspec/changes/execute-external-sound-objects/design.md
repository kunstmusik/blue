## Context

Electron runs `External` sound objects and `Machine` objects configured with `EXTERNAL` score generation through `packages/blue-score-host/index.cjs` and `packages/blue-app/src/main/external-executor.ts` (`fff17d9bf`). Rust already preserves the model and XML fields and refuses execution until a permission model exists. Blue now has `ScriptKind`, `script-permissions.json` (`version: 1`), `Settings → Scripts`, `Project Properties` Withdraw rows, and `permitted_unattended` gating for JavaScript, Java, and Clojure libraries.

## Decisions

### Permission model

- Add `ScriptKind::External` and `PermissionKind::External` (serialized as `"external"` in `script-permissions.json`, `version: 1`).
- `ProjectDocument::script_source(ScriptKind::External)` hashes both command lines and input text bodies across every stored `Content::External` and `Content::Machine(EXTERNAL)` object (including Library, `PolyObject`, Clips, Blue Live, and `Frozen` originals).
- `ProjectDocument::external_commands(&self) -> Vec<String>` returns the unique non-empty command lines for prompt display.
- The prompt displays the shell-execution warning **before** any project text:
  > External commands run shell commands on this computer with your account's permissions. They can read, change and delete your files and use the network.
- It lists sanitized (`visible(...)`) unique external command lines (scrollable/capped like Clojure libraries) and offers `Don't Allow`, `Allow Once`, and — only for saved projects with no unsaved External changes, matching `ClojureLibraries` — `Always Allow`.

### Revocation and unattended callers

- Expand `revocations` from `[u32; 3]` to `[u32; 4]` covering `JavaScript`, `Java`, `External`, and `ClojureLibraries`.
- Withdrawing or revoking cancels running/waiting operations and clears `host.external = false`.
- Unattended/MCP callers (`permitted_unattended`) never open a prompt and refuse unauthorized External projects with `EXECUTION_REQUIRED`.
- MCP edits that alter any External command or text body revoke the project's `External` grant via `control_actions.rs`.

### Host execution (`rust/crates/blue-host/src/external.rs`)

Follows MIT `packages/blue-score-host/index.cjs` and `packages/blue-app/src/main/external-executor.ts` (`fff17d9bf`):

- **Default off:** `blue_host::Options.external: bool` defaults to `false` and returns `EXTERNAL_DISABLED` before creating any temp file or spawning any process.
- **Working directory:** canonical `options.project_dir` if present and an existing directory; otherwise `std::env::temp_dir()`.
- **Temp files:** exclusive `create_new(true)` (Unix mode `0o600`), random hex suffix, RAII `Drop` cleanup:
  - `blue-ext-in-<hex>.txt` (always created with input text)
  - `blue-ext-out-<hex>.sco` (created only when `commandLine.contains("$outfile")`, backdated via `File::set_modified` to `2000-01-01T00:00:00Z` to detect untouched empty output).
- **Command template:** append ` $infile` when `$infile` is absent; substitute all `$infile` and `$outfile` occurrences.
- **Shell and teardown:**
  - Unix: `/bin/sh -c <cmd>` with `CommandExt::process_group(0)`, terminated via `kill(-pid, SIGKILL)`.
  - Windows: `powershell.exe -NoProfile -Command <cmd>` with `CREATE_NO_WINDOW` (`0x0800_0000`), terminated via `taskkill.exe /pid <pid> /T /F`.
- **macOS `PATH` augmentation:** mirrors `buildExternalProcessEnv` without mutating process env.
- **Limits and cancellation:** 1 MiB cap per stdout/stderr stream and on `$outfile` reads; 30 s default timeout (respecting shorter caller timeout when configured); polling `options.cancelled`.

## Electron UI reference

- Source: `packages/blue-app/src/main/external-executor.ts` and `packages/blue-score-host/index.cjs`
- Revision: `fff17d9bf`
- Capture baseline: External command permission prompt and `Settings → Scripts` Allowed Projects row compared with existing GPUI prompts and settings in the dark theme at 100% zoom.

## Constitution and license review

Original Rust implementation within existing GPL/MIT workspace scopes following MIT `@blue/score-host` and Electron `external-executor.ts`. Zero new crates, zero `Cargo.lock` changes, zero C++ engine changes, and zero `.blue` XML format changes.
