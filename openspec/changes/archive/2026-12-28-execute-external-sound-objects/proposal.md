## Why

`External` sound objects (and `Machine` objects using `EXTERNAL` score generation) run user-authored shell commands to generate Csound score text, matching Electron's `@blue/score-host` and `external-executor.ts`. GPUI currently defers and refuses all External execution pending an explicit host-execution permission design. The project owner approved implementing `External` execution built on the existing project script permission system on 2026-12-25.

## What Changes

- Add `ScriptKind::External` and `PermissionKind::External` (`"external"` in `script-permissions.json`, `version: 1`) with an explicit shell-execution warning and sanitized preview of the project's unique external command lines before authorization.
- Implement safe, cancellable, bounded external command execution in `blue-host` matching Electron's `$infile`/`$outfile` substitution, exclusive temp-file cleanup, macOS GUI `PATH` augmentation, 1 MiB output caps, timeout, and process-group termination.
- Wire permissioned External execution across Score compilation/playback/disk render, Score Object Test, Clips (initial compile only, never on live edit refresh), and Blue Live, while keeping unattended/MCP callers refusing unauthorized External projects and revoking grants on MCP edits.
- Expose External grants in Settings → Scripts (`Allowed Projects`) and Project Properties (`Withdraw`).

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: External command permission prompt, settings list, Project Properties withdrawal, and unattended refusal.
- `host-execution`: Disabled-by-default bounded external score command runner.
- `csd-generation`: External script-need tracking, fingerprinting, Score Object Test, and live-refresh refusal.

## Impact

- `rust/crates/blue-data`, `rust/crates/blue-host`, and `apps/blue-gpui`
- No C++, XML format, `Cargo.lock`, or new dependency change.
