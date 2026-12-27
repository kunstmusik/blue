## Implementation

- [x] 1.1 Use a real, silent Csound performance driven in 64-frame blocks at 48 kHz. Remove a saved stereo delay and restore a fresh instance 64 to 448 frames later. Repeat from a restored instance. Compare independent PCM predictions for both lanes, including the first echoes at 624 and 912 frames.
- [x] 1.2 Cover a cancelled removal and a restoration after expiry. Verify distinct processor ownership, applied revision and actual frame at every transition, including held source continuity and no duplicate processing. Keep block-controlled audio and desktop interaction evidence separate.

## Delivery

- [x] 2.1 Checks — Build and run the affected native CTests against Csound with no skips. Verify pre-receipt Undo through the existing Workbench cases. Run the parity inventory checker and scoped formatting. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check scope and continued attribution.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/host-execution/evidence.md` and update the roadmap, gesture matrix and Electron inventory. Validate with `pnpm spec:ready measure-rapid-mixer-delay-undo` before archiving.
