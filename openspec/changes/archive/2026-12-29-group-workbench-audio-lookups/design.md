# Design

## Context

Workbench retains one cancellation token for AudioFile source selection and another for missing-audio discovery. Both support replacement while a worker is running and both end on project retirement. Discovery can transfer its token to the repair dialog. The existing desktop-workbench requirements cover stale scans and cleanup of unadopted files.

## Goals / Non-Goals

Make request identity and cleanup explicit for these two lookups. Keep the startup lease, file picker serialization, dialog, focus, editor draft and staging lifetimes with their current owners. Leave rendering, script inspection, playback and timeline interaction unchanged.

## Decisions

- Keep a private audio lookup owner on each Workbench. A browse and a discovery may overlap. Replacing one cancels only the old request of that kind, including when a new scan finds no usable scope or paths.
- Use the existing shared atomic flag as request identity. Release stores cancel worker access. Only a matching completion can take the slot. A successful completion detaches the token without signalling cancellation so the repair dialog can continue using its scope.
- Cancel both pending slots on close, replacement or quit through project retirement and retain drop as a fallback. Repeated cancellation is safe. Workers keep weak UI handles and release staging or the startup lease on discarded replies.
- Retain the existing window, project, revision, media access, prompt, draft and selection checks at publication. Keep permission revocation and focus handling in their existing owners. The new state holds no authority to read files or submit edits.

- An AudioFile browse and the shared Track and Clips import capture the project grant alongside the root. Save As and regrant retire that flag even when the directory is unchanged. Pass it to host reference selection, check before entering project storage and during staging, and reject a revoked copy before publication. Keep the separate single-use picker or drop authority for external sources. Cleanup still removes abandoned staging.
- If a detached window or editor disappears after selection, discard its worker result and abandon only the matching browse token.

## Risks / Trade-offs

Clearing both slots when a single request finishes could interrupt an unrelated lookup. Cancelling a completed scan could invalidate an open repair dialog. Exercise those interleavings deterministically and run existing headless chooser, repair and startup cases.

## UI scope

No visible change. Only pending work ownership and enforcement of existing audio grants change. Controls, theme, focus, layout and native picker requests remain unchanged.

## Constitution and license review

Reviewed ownership, history, host isolation, parity and licensing before and after design. Original Rust changes stay in the GPL-3.0-or-later desktop. No new third-party material or runtime, build or packaging dependencies. No changes to grant policy, host services, XML, shipped assets or notices.
