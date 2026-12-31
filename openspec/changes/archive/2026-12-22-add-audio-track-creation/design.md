# Design: Audio-mode Track creation with linked mixer provisioning

## Architecture

### 1. `Mixer` group and source-channel invariants

`Mixer` stores all grouped Track channels followed by flat Orchestra channels in `sources: Vec<Channel>`. Each `Group { association, name, end }` in `mixer.groups` describes a contiguous prefix range ending at `end` (monotonically non-decreasing, strictly bounded by `sources.len()`).

New helpers on `Mixer` encapsulate all range arithmetic:

- `authored_track_channel(project, track_id)` builds a default Track channel with:
  - `name: String::new()` (empty, matching `SoundLayer::authored`, NOT `Channel::default().name` which is `"Master"`).
  - `association: track_id.to_owned()`.
  - `output: "Master"`, default `values`/`automation`, `muted: false`, `solo: false`, `mode: "balance"`, empty `chains`.
  - Five globally unique parameter IDs allocated against `project_binding_ids(project)` using prefix `mixer-track-{track_id}-parameter-{i}`.
- `plan_track_group_channel(score_groups, score_slot, group_id, track_id)`:
  - Rejects duplicate/existing associations for `group_id` or `track_id` with `EditError::InvalidMixerGroupAssociation`.
  - Finds the first `Group::Tracks` at or after `score_slot` whose `unique_group_slot(id)` exists; inserts before it (or at `self.groups.len()`).
  - Places `source_pos` at the preceding group's `end` (or `0`), keeping grouped Track channels strictly before flat Orchestra channels.
- `plan_track_layer_channel(score_groups, score_group_slot, group_id, track_layers, layer_slot, track_id)`:
  - Rejects existing association for `track_id` with `EditError::InvalidMixerGroupAssociation`.
  - Counts matching `mixer.groups` for `group_id`:
    - `> 1`: returns `Err(EditError::InvalidMixerGroupAssociation)`.
    - `1`: finds insertion position matching the first following layer in `track_layers[layer_slot..]` already present in that group's range, else the group's `end`. Returns `create_group = false`.
    - `0`: rejects if `group_id` is referenced elsewhere in `mixer` (`InvalidMixerGroupAssociation`); otherwise plans a new `Group` aligned with Score order and returns `create_group = true`.
- `insert_provisioned_track_channel` and `remove_provisioned_track_channel` atomically update `sources` and every subsequent `group.end` offset, validating invariants before mutating on undo.

### 2. `IdentityIndex` source-channel keys

Refactor or mirror `insert_mixer_channel` / `remove_mixer_channel` to support `MixerChannelSlot::Source(i)` via `insert_mixer_source_channel` and `remove_mixer_source_channel`. All affected `channel_slots` entries from `slot..` are refreshed, chain entry locations and effect opcode maps are preserved, and `debug_validate` checks every invariant.

### 3. Atomic commit, undo, and redo

User-initiated `StructureEdit::RemoveGroup` / `RemoveLayer` continue to reject linked Tracks (`EditError::LinkedScoreStructure`).
To allow exact undo/redo of Audio-mode `AddGroup` / `AddLayer`:

- `Detached::Group` and `Detached::Layer` carry `mixer: Option<DetachedTrackMixer>`.
- Trusted history-only variants `Detached::DetachGroup` and `Detached::DetachLayer` store the target `NodeId` and optional `DetachMixerRef { group_index, source_index, channel_key, remove_group }`.
- Every validation and key allocation happens before mutating `project.score`, `project.mixer`, or `IdentityIndex`.
- On undo, `DetachGroup` / `DetachLayer` removes both the Score node and the exact provisioned Mixer channel (and `Group` if created by the undone op) and captures them in `Detached::Group` / `Detached::Layer`.
- On redo, `restore` re-inserts both at their original slots with their exact `GroupKey`, `LayerKey`, `MixerChannelKeys`, and five parameter `uniqueId`s.

### 4. Event mode, UI, and live invalidation

- `MuteSoloMode::Event` does not provision mixer entries and preserves existing XML and CSD output.
- `StructureChange::GroupAdded` and `StructureChange::LayerAdded` are unchanged so callers and serialization formats stay stable.
- Both `Mixer` panel and `Timeline` / `Clips` panels re-project on revision changes, and live/shared engine invalidation handles `ChangeKind::Structure` changes when mixer topology shifts.

## UI scope

No visible change. Existing Score Manager, Clips (`Add Track Layer`), Score Timeline, and Mixer controls and layouts are unchanged; this change removes the `blue-data` rejection in Audio mode so those existing controls work and synchronize with the Mixer.

## Constitution and license review

This change uses only original Rust implementation code within the existing GPL-3.0-or-later repository scope (`blue-data` and `apps/blue-gpui`). No runtime, build, or packaging dependencies, third-party code, or bundled assets are added or modified. All mutations preserve canonical `.blue` XML round-trip integrity, revision-bound `ProjectHistory` undo/redo with stable identities, and strict rejection of ambiguous or conflicting mixer associations.
