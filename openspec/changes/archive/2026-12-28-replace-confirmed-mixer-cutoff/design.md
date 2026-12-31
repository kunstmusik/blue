## Context

Electron's packages/blue-app/src/main/live-mixer-reconciliation.ts requests a restart when an existing definition key changes. Rust deliberately goes further for the exact private filter recognized in Phase 308a. The requested dynamic Mixer can replace its processor safely only when a new definition has been qualified against the active owner.

## Decisions

Use only an enabled, unbound, single private filter on Master Post at the identical ordered site. Require the same stable effect and UDO keys, local name, layout and unchanged approved form. Allow only a changed validated numeric cutoff. Keep processor equality strict. Use a fresh token and fresh private state and retire the original only after successful publication. Count draining resources, retain prior audio on failed preparation and preserve replay guidance for unsupported edits.

The stock Mixer serializes the new processor and the retiring tail. Verify the actual order and both 10 ms envelopes against an independent stereo calculation. No claim of parallel crossfading. Do not activate the extension if it cannot be verified. Unsupported dependency changes, patching a delay, shared playback, moving while redefining and editing a bypassed processor stay outside this path.

## Risks and verification

Preserve the heard version on cancellation, stale replies, rejected edits and capacity refusal. Check project history including Undo and Redo, desktop handoff, rapid reversals, rejection and restoration, retirement and the unchanged right lane. Record simulated cases separately from actual audio. Scope rollback to the admission exception.

## UI scope

No visible change. The existing effect definition editor and pending status own the interaction.

## Constitution and license review

Original Rust and a native MIT-scope regression test within the existing license scopes. No runtime, build, packaging or Node dependencies added. No new platform, device or script authority.
