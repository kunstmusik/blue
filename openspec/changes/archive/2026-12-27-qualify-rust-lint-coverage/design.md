## Context

The Apple silicon lint trial did not establish whether the platform-specific code compiles cleanly under the same checks.

## Goals / Non-Goals

Preserve project files, public APIs, behavior, platform support and the independent Rust workspaces.

## Decisions

Exercise both workspaces with `clippy::undocumented_unsafe_blocks` and `clippy::dbg_macro` on available hosts. Include physical MIDI, desktop test targets and optional features. Review actual CI jobs and leave unqualified combinations visible.

## Risks / Trade-offs

Distinguish direct trials from ordinary CI and simulated devices. Require Linux and Windows qualification before enabling permanent enforcement. Preserve the existing macOS, Linux and Windows jobs.

## UI scope

No visible change. No user interface comparison is required.

## Constitution and license review

Use only original changes within the existing Rust scope. Preserve file provenance, including notices on data derived from Electron. No dependencies, platform APIs, production Node use, permissions or packaging changes.
