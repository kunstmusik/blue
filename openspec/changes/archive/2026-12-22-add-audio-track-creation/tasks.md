## Implementation

- [x] 1.1 Add `insert_mixer_source_channel` and `remove_mixer_source_channel` to `IdentityIndex` in `rust/crates/blue-data/src/project/editing/identity.rs`.
- [x] 1.2 Add `Mixer` Track provisioning helpers (`authored_track_channel`, `plan_track_group_channel`, `plan_track_layer_channel`, `insert_provisioned_track_channel`, `remove_provisioned_track_channel`) in `rust/crates/blue-data/src/project/mixer.rs`.
- [x] 1.3 Update `rust/crates/blue-data/src/project/score/structure/layout.rs` to provision linked Mixer group/channel on Audio-mode `AddGroup { Track }` and `AddLayer` on `Group::Tracks`, detach both atomically on undo via trusted history variants, and remove `EditError::TrackCreationNeedsMixer` from `error.rs`.
- [x] 1.4 Verify live/shared engine invalidation and Score/Clips/Mixer panel reactivity for structural Track additions, undo, and redo.
- [x] 1.5 Add comprehensive `blue-data` tests in `rust/crates/blue-data/tests/score_layout.rs` and GPUI tests in `apps/blue-gpui/src/workbench/timeline/manager/tests.rs` and `apps/blue-gpui/src/workbench/clips/tests.rs`.

## Delivery

- [x] 2.1 Checks — Run `portable fmt --all -- --check`, `portable clippy --workspace --all-targets --offline -- -D warnings`, `node rust/toolchain.mjs portable test -p blue-data --test score_layout --offline`, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance`, `pnpm spec:check`, `node scripts/check-electron-parity.mjs`, and `git diff --check`.
- [x] 2.2 Licensing — Verify original Rust code remains within the existing GPL-3.0-or-later scope with zero new dependencies or bundled assets.
- [x] 2.3 Review — Complete independent adversarial review loop until `NO ACTIONABLE FINDINGS`, fix all 4 findings (`UNLINKED_ASSOCIATION` rejection, non-group association collision checks, single-closure key allocation, and edge-case regression tests), and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` with results and verification counts.
