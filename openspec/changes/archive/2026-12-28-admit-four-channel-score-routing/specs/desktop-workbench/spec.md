## ADDED Requirements

### Requirement: Deliver desktop four-channel Score routing

The desktop SHALL retain the four compiled outputs when negotiating the supported dry ordinary routing companion.

#### Scenario: Edit and reverse a route during playback

- **WHEN** a running eligible four-channel Score changes its main output route through an existing Subchannel
- **THEN** the desktop delivers the route, Undo and Redo on the same pass with the compiled meter layout

#### Scenario: Fall back without a stereo substitution

- **WHEN** the host declines this optional companion or a later processor cannot be admitted
- **THEN** the desktop preserves the four-channel ordinary startup or the previous confirmed mix respectively
- **AND** project editing remains available

#### Scenario: Preserve a queued mute before a gain increase

- **WHEN** a mute is requested before a gain increase during routed startup or playback
- **THEN** combining queued requests preserves the switch before that increase
- **AND** if the switch is refused, the increase waits for a confirmed switch or correction
