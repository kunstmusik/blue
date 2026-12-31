## Context

Electron's automation/parameter.ts quantizes after interpolation. Descending values receive the 0.99 resolution bias before flooring. Java and native engine comparisons distinguish the exact decimal scale. An authored 0.30 grid descending from unity can produce 1.2. The existing BSB knob owns a continuous manual value even when the line uses decimal resolution.

## Decisions

Keep the same immutable binding and exact decimal representation used by the stock writer. Admit only positive resolutions proven safe throughout the unit range. Preserve the existing restrictions on cuts, tempo changes and shape. Do not gain access by rounding a bad grid or clipping the output. Send the exact resolution on automated amounts only. Fixed values, previews and mode channels use inactive resolution. Verify shape and retained bindings on history and stale receipts.

## Risks and verification

Compare against fresh startup, authored XML and the native evaluator in both directions including the descending bias. Exercise nonzero playback start with distinct initial and outgoing values. Reject unsafe grids and unsupported tempo projections. Use guarded stereo to check off-grid manual levels and return to the elapsed quantized line. Roll back by declining live admission for positive resolutions.

## UI scope

No visible change. Existing pasted content and knob interaction. No new designer property.

## Constitution and license review

Original Rust within the current package licenses, existing fixtures and reference behavior. No new dependency, external asset, platform permission or Node runtime.
