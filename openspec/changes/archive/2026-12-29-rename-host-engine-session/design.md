# Design

## Context

The same private worker launches a child, confirms peer ownership, serves a single pass and reaps on exit for macOS, Linux and Windows. The existing public EngineSession and Windows file identity exports must remain stable. The library tests also invoke an exact scripted peer by name.

## Goals / Non-Goals

Rename the common engine module and isolate the existing process adapters. Keep endpoint policy, session state, cancellation, request sequencing, fallback, child ownership and staged file cleanup intact. Avoid new abstractions for OS services.

## Decisions

- Move the module and its directory at the same depth. Update crate paths and restricted visibility. Leave platform conditions, UnixIpc and std OS paths in place. Shared session code keeps private endpoints and staged file lifetimes. POSIX and Windows leaves own launch identity generation, child creation, diagnostic capture, exit and reaping details. The same Drop path invokes reap.
- Preserve existing macOS/Linux socket pairs, termination grace and escalation. Windows retains its piped readers, reader joins and owned process termination. Keep Windows handle checks in the existing staged file module. No new APIs or unsafe operations.
- Map the old engine test prefix to engine::session::. Keep all test suffixes. Update the scripted subprocess selection and require all three named file cleanup results in the Windows workflow and validator. Keep dated command transcripts as recorded.

## Risks / Trade-offs

A stale filter can silently select no cases. Compare complete and ignored lists after the one prefix substitution and run an opt-in scripted peer check. Validate the workflow and distinguish source, target compilation and native platform execution. Native Windows qualification remains a separate check.

## UI scope

No visible change. This is internal Rust host, workflow and source navigation work.

## Constitution and license review

Reviewed engine isolation, native service boundaries and license requirements before and after design. The same GPL-3.0-or-later source stays within its owning package. Keep protocol references, safety comments and notices. No added material, runtime, build or packaging dependencies or changes to distribution.
