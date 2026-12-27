## Context

Electron Mixer ChannelStrip and Send controls allow immediate feedback while adjusting the level. The existing desktop already coalesces previews for compiled controls. A flat address cannot express graph and pass lifetimes.

## Decisions

Use the immutable handle list issued by the host after route adoption. Keep active-session and revision checks on the worker. Reconcile the final gesture against current route audio even on cancellation and identical graph commits. Retain the existing fixed channel path. Test refusal, interleaving and session retirement before claiming feedback for more controls.

## UI scope

No visible change. Keep the existing controls, geometry, labels and shortcuts. The change affects sound during existing gestures.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
