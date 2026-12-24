## ADDED Requirements

### Requirement: Mixer channel for each instrument

An Orchestra edit MUST leave each instrument ID with exactly one linked source channel. The channel MUST change in the same history step as the instrument. Opening a project MUST NOT change its channels.

#### Scenario: Add, paste or import

- **WHEN** an instrument is added, pasted, duplicated or imported
- **THEN** it has a new channel with default values that is routed to Master, and one undo removes both

#### Scenario: Renumber

- **WHEN** the ID of an instrument changes
- **THEN** its channel follows with its level, effects, Sends and automation

#### Scenario: Rename

- **WHEN** an instrument is renamed
- **THEN** its channel follows if it still has the old instrument name, and keeps a name that the user chose

#### Scenario: Remove and undo

- **WHEN** an instrument is removed and the removal is undone
- **THEN** its channel is removed with it and returns with the same identity, effects, Sends and automation

#### Scenario: Shared ID

- **WHEN** one of two instruments with the same ID is removed
- **THEN** their channel stays

#### Scenario: Channel written by Blue 2

- **WHEN** an existing channel has no association and its name is the ID of an instrument
- **THEN** the next Orchestra edit links it and keeps its settings

#### Scenario: Channel without an instrument

- **WHEN** a file contains a channel that matches no instrument
- **THEN** Orchestra edits keep it

## MODIFIED Requirements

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

- **WHEN** a composer creates a Track group or layer in Event mode, or removes a linked Track group or layer
- **THEN** creation in Event mode does not modify the mixer or CSD output
- **AND** removal also removes the linked channel list or channel in the same history step, and undo restores both with their identities, effects, Sends and automation
