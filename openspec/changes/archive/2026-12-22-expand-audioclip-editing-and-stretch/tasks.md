## Implementation

- [x] 1.1 Extend `apps/blue-gpui/src/workbench/sound_object_editor/track_clip/waveform/edges.rs` and `waveform.rs` with fade-in/fade-out overlays, top-band fade handles (respecting `reverse` and output-to-source scaling), and interior passage slip drag.
- [x] 1.2 Widen `PreparedCopy` in `apps/blue-gpui/src/workbench/timeline/audio/import.rs` and enable `AudioFile` copy-on-import with cancellation fencing and collision handling in `apps/blue-gpui/src/workbench/score_panel/sound_object.rs`.
- [x] 1.3 Generalize `scheduled_track.rs`, `bindings.rs`, and `track_media.rs` to support multiple audio-only Tracks with independent dry mixer routing and per-Track mono classification.
- [x] 1.4 Verify `blue-host` `wire::publish_track` and `unix/track_media.rs` handle multi-Track prepared scores cleanly.
- [x] 1.5 Add GPUI tests for waveform fade/slip gestures and `AudioFile` copy-on-import, plus `blue-data` and `blue-host` tests for multi-Track prepared media and constant-tempo synced regions in multi-tempo projects.

## Delivery

- [x] 2.1 Checks — Run `node rust/toolchain.mjs portable fmt --all -- --check`, `node rust/toolchain.mjs portable clippy --workspace --all-targets --offline -- -D warnings`, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance`, `pnpm spec:check`, `node scripts/check-electron-parity.mjs`, and `git diff --check`.
- [x] 2.2 Licensing — Verify original Rust code remains within existing GPL-3.0-or-later scope with zero new dependencies or bundled assets.
- [x] 2.3 Review — Complete independent adversarial review loop until `NO ACTIONABLE FINDINGS`, fix all 7 Round-1 source findings plus Round-2 vacuous test assertion, and re-run affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/host-execution/evidence.md` with verification counts and limits.
- [x] 2.5 Visual — Compare GPUI waveform fade/slip handles and overlays against the Electron `AudioClipWaveformEditor.tsx` (`1b733fb30`) baseline captures and record the comparison and differences (noting headless/source verification where live screenshots are unavailable).
