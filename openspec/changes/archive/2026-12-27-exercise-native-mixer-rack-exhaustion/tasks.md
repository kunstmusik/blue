## Implementation

- [x] 1.1 Use the real cold compiler and a silent 16-rack fixture. Measure refusal with one draining rack, inside the expiry block, and successful explicit recovery with a fresh token after that block completes.
- [x] 1.2 Check that the confirmed mix, active owners and audio samples survive refusal. Cover a bypassed reservation and cancelled preparation. Keep the production Rust insert limits and distinguish processor capacity from compilation or token limits.

## Delivery

- [x] 2.1 Checks — Build and run the affected native CTests with real Csound, inspect results for skips and run the parity inventory checker. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check scope and continued attribution.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/host-execution/evidence.md` and update the roadmap, gesture matrix and Electron inventory. Validate with `pnpm spec:ready exercise-native-mixer-rack-exhaustion` before archiving.
