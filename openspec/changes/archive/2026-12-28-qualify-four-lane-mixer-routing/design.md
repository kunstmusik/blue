## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts exercises four-channel whole-CSD playback. Its profile has quiet rear lanes. Use nonzero distinct signals in all four lanes so truncation, channel swapping and crosstalk are detectable.

## Decisions

Carry compiled width into the existing routing model, generated site and bus operations and scratch limits. Keep Mixer last, Master last within the Mixer and original gates and meter order. Admit only proven dry ordinary four-channel layouts with panning disabled. Deny narrower fallback companions, unsupported widths and processors without weakening existing stereo contracts. Additional processor compilation and gesture qualification follow separately.

## Risks and verification

Use a controlled silent child to verify initial lanes, one adopted routing or gate change and its reversal. Measure the four lanes independently. Verify width mismatch fails before mutation and existing stereo behavior stays covered. Document supported routing scope and remaining gaps. Withdraw the wider admission if the runtime cannot preserve all lanes.

## UI scope

No visible change. Compiler and host tests only.

## Constitution and license review

Original implementation and synthetic signals within the existing Rust licenses. Electron and the existing engine serve as behavior references. No new dependencies or platform services.
