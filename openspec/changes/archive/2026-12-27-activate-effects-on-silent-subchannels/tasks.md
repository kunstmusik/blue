## 1. Activate, bypass and resume a Subchannel delay

- [x] 1.1 Check the Electron and GPUI menu and playback references. Exercise Duplicate, Enable, Add Send, Bypass and Enable again on both taps in live_delay/silent.rs with stopped history and canonical XML comparison before save and after reopen.
- [x] 1.2 Measure the first signal and feedback through the tail using live_delay/occupied/reference/silent.rs and one private Score pass per case. Check placement without audio publication, activation and first input separately.
- [x] 1.3 Reject one-block-late processing in both channels. Use the shared disk reference to verify the fresh render after save and reopen.
- [x] 1.4 Check the installed processor keys and switches after every acknowledgement. Compare bypass and resumption through both fades, paused memory, direct path and release. Reject continuous hidden processing and restart.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test silent_subchannel`, related live_delay and cold_inserts tests, the explicit ignored silent_subchannel Pre/Post captures with BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm unchanged dependencies, provenance, notices and packaging.
- [x] 2.3 Review — Resolve independent adversarial findings on activation ownership, Send placement, first echo, timing, history and new Node requirements or helper responsibilities. Repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, the live Mixer gesture matrix, roadmap and Electron parity inventory. Separate setup, simulated gestures, PCM, stopped history and outstanding platform checks.
