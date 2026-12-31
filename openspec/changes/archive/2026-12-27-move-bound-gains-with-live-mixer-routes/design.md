## Context

Electron's live-routing-reconciliation.ts reconciles the processor occupying each site. Rust already supports a single manual gain and control handoff at a fixed site. Moving that writer needs a separate identity check from a delay.

## Decisions

Start with the admitted Master Post binding. Do not infer an owner from a display name, or treat two absent delay descriptors as a matching gain. Compare the processor and binding before publishing, preserving the previous placement until the host confirms the change. Test writes after movement and ownership changes, including rollback. Keep the existing control identity when a qualified automation lane takes or relinquishes the writer. Block unqualified automation, stale previews and queued knob writes without replaying stale values. Distinguish unrelated literal channel writes from aliases and computed destinations. Verify continuous audio using a held deterministic fixture.

## UI scope

No visible change. Existing Mixer controls and gestures remain in use.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
