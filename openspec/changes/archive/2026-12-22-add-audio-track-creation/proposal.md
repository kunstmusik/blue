# Proposal: Audio-mode Track creation with linked mixer provisioning

## Problem

In `blue-data`, `StructureEdit::AddGroup { group_type: ScoreGroupType::Track, .. }` and `StructureEdit::AddLayer` on `Group::Tracks` currently return `EditError::TrackCreationNeedsMixer` whenever `score.mute_solo_mode == MuteSoloMode::Audio` (whether `mixer.enabled` is `true` or `false`). As a result, composers cannot create new Track layer groups or Track layers from Score Manager or Clips (`Add Track Layer`) in Audio-mode projects.

## Change

Allow creating Track layer groups and Track layers when `score.mute_solo_mode == MuteSoloMode::Audio` by atomically provisioning the linked Mixer `channelList` group (when creating a Track group or adding to an unlinked Track group) and default linked `channel` (with empty authored name, `Master` output, default fader/pan values, empty pre/post chains, and five globally unique parameter IDs) inside the same project document mutation and `IdentityIndex` update.

## Scope

- `blue-data`:
  - Add source-channel insertion/removal on `IdentityIndex` mirroring submix channel handling.
  - Add `Mixer` planning, authoring, insertion, and removal helpers preserving `groups` range (`end`) invariants and strict ordering of grouped Track sources ahead of flat Orchestra sources.
  - Provision linked Mixer group/channel atomically on Audio-mode `AddGroup { Track }` and `AddLayer` on `Group::Tracks`, regardless of whether `mixer.enabled` is `true` or `false`.
  - Use trusted history detach variants on undo so undoing a newly provisioned Track group or layer cleanly detaches both the Score node and the provisioned Mixer entries, preserving exact `GroupKey`, `LayerKey`, `MixerChannel` `NodeId`, and parameter `uniqueId`s across redo.
  - Remove the unused `EditError::TrackCreationNeedsMixer` variant.
- `blue-app` / `apps/blue-gpui`:
  - Verify Score Manager, Clips (`Add Track Layer`), Score Timeline (`LayerMuteSoloAuthority::Audio`), Mixer panel reactivity, and live/shared engine invalidation when Track groups/layers are created, undone, and redone in Audio mode.
- Out of scope:
  - Changing `MuteSoloMode::Event` Track creation (must not touch `mixer` or alter CSD).
  - Changing user-initiated `StructureEdit::RemoveGroup` / `StructureEdit::RemoveLayer` link-protection rules (`EditError::LinkedScoreStructure`).
  - Reconciling pre-existing unlinked Track groups/layers unrelated to the edit.

## Impact

- `rust/crates/blue-data/src/project/editing/identity.rs`
- `rust/crates/blue-data/src/project/editing/error.rs`
- `rust/crates/blue-data/src/project/mixer.rs`
- `rust/crates/blue-data/src/project/score/structure/layout.rs`
- `rust/crates/blue-data/tests/score_layout.rs`
- `apps/blue-gpui/src/workbench/timeline/manager/tests.rs`
- `apps/blue-gpui/src/workbench/clips/tests.rs`
- Any live engine invalidation path found to miss structural mixer topology changes.
