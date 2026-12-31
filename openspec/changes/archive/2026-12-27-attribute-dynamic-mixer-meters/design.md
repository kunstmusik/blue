## Context

Electron live-routing-bindings.test.ts and engine-bridge.ts bind meters to current identities. Native ZmqHandler publishes route_<slot>_<incarnation> through the existing engine.meters subscription. Ordinary MeterTaps scales by the current Csound 0dbfs. Preserve that convention on new Subchannel taps.

## Decisions

Reuse the confirmed pass-local bindings and event drain. Carry dynamic results separately where necessary to preserve stock layout, sequence and peak holds. Reject malformed and stale values. Do not create application polling per sample or mutate project history for readback.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx at 1957e3864 and MeterCanvas.tsx in the same directory. Compare the existing strip layout, peak display, clear and silence states with the existing Mixer capture baseline. Preserve geometry, labels, controls and color. Existing Mixer meter bars receive newly attributed measurements. Compare ownership and levels with the reference and record remaining physical checks separately.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
