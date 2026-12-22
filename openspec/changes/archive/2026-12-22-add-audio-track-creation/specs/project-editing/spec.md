## ADDED Requirements

### Requirement: Audio-mode Track creation with linked mixer provisioning

When a project uses Audio track mute/solo mode, adding a Track group or Track layer SHALL atomically provision its linked mixer channel list (if absent) and default mixer channel, regardless of whether the mixer is enabled, with exact undo and redo identity parity.

#### Scenario: Add Track group and Track layer in Audio mode with mixer enabled or bypassed

- **WHEN** a composer adds a Track layer group or adds a Track layer to a linked Track group while `trackLayerMuteSoloMode` is `audio`, with `mixer.enabled` either `true` or `false`
- **THEN** the project creates the Track group or layer together with its linked `channelList` (when creating the group) and a linked `channel` whose authored name is empty, output is `Master`, defaults match `Channel::default()`, and parameter IDs are globally unique
- **AND** grouped Track source channels remain strictly ahead of flat Orchestra source channels and all existing group ranges remain intact
- **AND** XML reload round-trips identically, CSD generation succeeds, and the mixer snapshot exposes the new strips with matching `group_association` and `association`

#### Scenario: Add Track layer to an existing unlinked Track group in Audio mode

- **WHEN** a composer adds a Track layer to an existing Track group that does not yet have a matching mixer `channelList` in Audio mode
- **THEN** the project creates both the missing `channelList` (with the group's name and association) and the new Track's linked `channel`
- **AND** undoing the addition removes both the Track layer and the newly created `channelList` back to the exact prior XML

#### Scenario: Exact undo, redo, and linked control synchronization

- **WHEN** a composer commits an Audio-mode Track group or layer addition, renames or gates it, or undoes and redoes the addition
- **THEN** undo restores the exact prior XML without leaving orphan mixer entries, while redo restores the exact `GroupKey`, `LayerKey`, `MixerChannel` ID, and five parameter `uniqueId`s
- **AND** renaming the group syncs both Score and Mixer names, renaming the Track syncs both names, and muting/soloing the Track updates the linked Mixer channel when the mixer is enabled

#### Scenario: Atomic rejection on ambiguous mixer association

- **WHEN** an Audio-mode Track layer addition targets a group whose association matches multiple mixer channel lists or conflicts with an existing mixer association
- **THEN** the operation fails with `EditError::InvalidMixerGroupAssociation` without altering project XML, revision, identities, or history

#### Scenario: Event mode and linked deletion rules remain unchanged

- **WHEN** a composer creates a Track group or layer in Event mode or attempts user-initiated removal of a linked Track group or layer
- **THEN** Event mode does not modify the mixer or CSD output
- **AND** user-initiated removal of a linked Track group or layer continues to fail with `EditError::LinkedScoreStructure`
