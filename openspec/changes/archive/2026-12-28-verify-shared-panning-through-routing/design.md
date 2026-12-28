## Context

Use Phase 270d and 270e and Electron Mixer code generation for the tap order, law and boost.

## Decisions

Keep a single Balance coordinate for a new Subchannel. Compare fixed stereo panners separately with held sources, actual routing and cancellation. Do not silently map unsupported modes to Balance.

## Risks and verification

Exercise shared Balance including reversal and two taps. Compare Stereo width, Dual Pan, law and boost with independent stereo inputs. Record any limits on adoption. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. Qualify playback and command behavior through existing controls and test seams.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
