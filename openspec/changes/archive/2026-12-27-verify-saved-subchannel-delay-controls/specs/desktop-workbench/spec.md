## ADDED Requirements

### Requirement: Live controls on a compiled Subchannel delay

During supported Clips-first playback the desktop SHALL preserve the held source and compiled Mixer when adjusting a saved manual Post Send into a fixed stereo Subchannel Pre delay or bypassing that processor.

#### Scenario: Preview and change an amount

- **WHEN** a composer previews a new Send level and cancels, then commits a change and undoes it
- **THEN** the output follows the preview and returns to the stored amount on cancellation, and the durable change and Undo affect the same Send

#### Scenario: Join and bypass

- **WHEN** Score joins the running session and the composer bypasses and restores that effect
- **THEN** the held source remains in the same session, its contribution follows the compiled bypass and the restored signal includes the delay
- **AND** the desktop does not claim unrelated structural Mixer changes have been applied
