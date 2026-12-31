## ADDED Requirements

### Requirement: Reassign a saved Send feeding a delay during shared playback

During eligible shared playback the desktop SHALL route a manual Send away from and back to its saved stereo Subchannel delay without restarting the held source.

#### Scenario: Edit and undo

- **WHEN** a composer sends the held source to Master instead of the saved delay and undoes that change
- **THEN** the same session follows both edits, and level and bypass still reach their correct owners

#### Scenario: Reject an unsupported route

- **WHEN** an edit cannot be applied to the active layout
- **THEN** the edit stays available for future playback and the desktop does not report it as sounding
