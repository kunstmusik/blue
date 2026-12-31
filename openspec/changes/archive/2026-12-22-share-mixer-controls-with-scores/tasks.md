## 1. Transitions and recovery

- [x] 1.1 Discard meter frames for one publication interval after transitions and run changes, with scripted tests for late frames.
- [x] 1.2 Add the opt-in real-engine test for refused Send recovery with measured audio.

- [x] 1.3 Give a new pass the routed Send state of its admitted mixer startup, tested through the production start path.

## 2. Shared control ownership

- [x] 2.1 Accept note moves that differ from the running startup only in live-owned values, with refusal tests for every structural change.
- [x] 2.2 Install and check the control and gate catalog on shared Scheduled and Track audio sessions.
- [x] 2.3 Select shared playback for eligible metered and unmetered mixer projects and keep ordinary playback for the rest.
- [x] 2.4 Deliver control and gate edits from the shared workers in history order with note moves, previews, pause, completion and fallback covered.
- [x] 2.5 Add opt-in real-engine tests that measure level, mute and note moves on shared Scores.

## Delivery

- [x] 3.1 Checks — Passed `pnpm rust:ui:verify` (1,347 passed, 0 failed, 65 ignored), `pnpm rust:verify` with 38 host CSD comparisons on Native Rust, Node WASM and Chromium WASM, `pnpm test:governance` (25 of 25), 25 opt-in host engine and scripted ZeroMQ peer tests and 14 opt-in desktop engine tests with captured PCM.
- [x] 3.2 Licensing — Original Rust inside the GPL-3.0-or-later scope with no new dependency, asset or C++ change.
- [x] 3.3 Review — An independent Opus 5.6 reviewer found one high, one medium and two low issues, then one startup race. All were fixed and retested, and the third round reported no actionable findings.
- [x] 3.4 Evidence — Updated `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/csd-generation/evidence.md`, plus the parity inventory and roadmap.
- [x] 3.5 Visual — Compared the diff with the views recorded in earlier matched Electron and GPUI screenshots. No Mixer or transport view code changed, so those captures still apply and no new ones were taken.
