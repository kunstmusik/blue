## Why

The Apple silicon lint trial did not establish whether the platform-specific code compiles cleanly under the same checks.

## What Changes

Exercise both workspaces with `clippy::undocumented_unsafe_blocks` and `clippy::dbg_macro` on available hosts. Include physical MIDI, desktop test targets and optional features. Review actual CI jobs and leave unqualified combinations visible.

## Capabilities

No runtime requirement changes. This is an engineering follow-up to the Phase 217 audit.

## Impact

Distinguish direct trials from ordinary CI and simulated devices. Require Linux and Windows qualification before enabling permanent enforcement. Preserve the existing macOS, Linux and Windows jobs.
