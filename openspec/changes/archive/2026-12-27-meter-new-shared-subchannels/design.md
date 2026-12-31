## Context

Electron's Mixer displays actual levels on each strip. The ordinary Rust meter pass already checks dynamic Subchannel ownership, while shared Project Audio uses a different stream.

## Decisions

Validate the compiler's shared meter keys and stereo width. Keep original and changing lanes independent within the same engine observation, using a single subscription and run token. Match the confirmed strip and lifetime through Undo, rejected moves, stale readings and transport resets. Compare against controlled captured audio.

## UI scope

No visible change. Reuse the existing Mixer strip meter, theme, zoom and peak controls. The change supplies its existing readout with confirmed samples.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
