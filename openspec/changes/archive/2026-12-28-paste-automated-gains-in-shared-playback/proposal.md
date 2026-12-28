## Why

When Score and Clips share a running engine, a composer should be able to paste a compatible automated gain without stopping the held voice. The desktop must not apply an old paste as a side effect of another edit.

## What Changes

- Connect explicit paste and eligible history to shared engine delivery on an admitted Master Post graph.
- Preserve ownership through confirmation, refusal, transport changes and shutdown.
- Verify simulated and real engine behavior separately.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Admit an eligible automated gain during shared playback.

## Impact

Shared gate projections, GPUI reconciliation and guarded tests. Existing commands and visual design. No new host protocol, platform permissions or file format.
