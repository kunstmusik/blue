## Context

Phase 238. Some older desktop requirements still call OSC local-only and treat the read-only MCP summary as the entire service. Editor, audition and output requirements also need precise boundaries before migration readiness can be assessed.

## Decisions

Compare the current host and desktop requirements, code, Electron service behavior and focused tests. Update complete requirement blocks without removing established scenarios. Keep opt-in OSC independent from authenticated MCP. Treat menu and title conventions, UDO identity, audition gates and managed Freeze as separate checks.

Retain the nonmodal Output path and explicit startup recovery. Defer an optional Csound error dialog and a global message-color preference to a settings change after desktop text and terminal-capability checks. Do not confuse the optional alert with per-profile message-level bits. Continue to validate owned PCM16 WAV artifacts for Freeze. Preserve manual navigation suspending Follow until the next run.

## UI scope

No visible change. This reconciles current desktop and host behavior in OpenSpec, retains the numbered historical Spec Kit specifications and grants no new execution or network access.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions.
