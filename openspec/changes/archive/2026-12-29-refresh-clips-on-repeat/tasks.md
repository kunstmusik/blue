## 1. Clip updates

- [x] 1.1 Prepare single clips for a compiled graph (`CompiledClipGraph`, `prepare_clip_updates_incremental`, Track instrument marks/numbers, per-clip content fingerprints, `launch_events_allow_empty`, and per-clip isolation without running scripts).
- [x] 1.2 Send later revisions to the engine and handle rejected and uncertain replies (`publish_clips_revision`, standby socket negotiation, `PublishAdmission`, `verify_snapshot_for`, `commands_in_flight` deferral, exact wire-limit checks, and engine-thread `record_applied`).
- [x] 1.3 Update loops at their repeat and use the latest version for launches (`ClipRefresher`, `ClipGraphState`, in-place loop refresh, one-shot/mode-change/cross-track retained instances, queued launch handling, `LiveEdit::Stored` clip removals, `self.live.advance`, and clip-only `SelectionEdit::ReplaceShared` classification).
- [x] 1.4 Show the notice only for clips that wait (`clips_waiting` / `clip_notice`, naming refused/over-limit clips and clearing when fixed, removed, or undone).

## Delivery

- [x] 2.1 Checks — Passed `portable fmt`, `gpui fmt`, `gpui clippy` (`default` + `zoom-probe`), `gpui build --locked`, `node scripts/rust-licenses.mjs` (portable 148, gpui 904), `pnpm test:governance` (26/26), `pnpm rust:verify`, `pnpm rust:ui:verify` (1,725 passed, 0 failed, 110 ignored), `blue-host --test clips_launcher -- --ignored` (8/8), and `engine::server::launcher::tests:: -- --ignored` (4/4, including `looping_clip_switches_pitch_at_repeat_while_other_track_and_one_shot_continue` on real `blue-engine` + `libzmq.5.dylib` + Csound 7).
- [x] 2.2 Visual — Compared matched Electron and GPUI screenshots at both sizes before and after editing with simulated playback status at half a cycle. See “Playing Clip after an edit” in desktop-workbench evidence for the separate paced engine results and independent review.
- [x] 2.3 Licensing — Confirmed no new dependency, `Cargo.lock` change, asset, or C++ source change (`rust-licenses.mjs`: portable 148, gpui 904 match).
- [x] 2.4 Review — Completed 3-round independent adversarial review (`Gemini Neon (High)`, `59fd2a2b-d8e1-494f-bff8-a0c91d812a05`): resolved 12 Round 1 findings (4 Blockers, 6 Majors, 2 Minors) and 2 Round 2 findings (`record_applied` deferral and `SelectionEdit::ReplaceShared` exact ID); Round 3 returned `NO ACTIONABLE FINDINGS`.
- [x] 2.5 Evidence — Updated `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/csd-generation/evidence.md`, and the Clips row in `openspec/electron-parity.md`.
