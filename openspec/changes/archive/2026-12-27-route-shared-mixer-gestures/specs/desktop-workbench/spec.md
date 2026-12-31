## ADDED Requirements

### Requirement: Edit Mixer routes on the shared launcher

On an eligible shared launcher the desktop SHALL admit the live Mixer with the sounding writer, reconcile changes through the existing history and audio queues and keep the shared epoch through transport joins and stops. Refused operations SHALL remain available for correction or replay.

#### Scenario: Use a new Subchannel

- **WHEN** the composer adds a Subchannel and Send while a Clip is held, then undoes the edit
- **THEN** the sounding levels follow the confirmed route and return to the dry level without restarting the Clip

#### Scenario: Share ownership

- **WHEN** another supported transport joins or exits the same ready graph
- **THEN** the routing baseline remains current and late work cannot publish to a successor session

#### Scenario: Unsupported graph

- **WHEN** the engine or authored startup cannot accept a live routing companion
- **THEN** the ordinary plan stays available without claiming a dynamic update

#### Scenario: A later fader must not install a deferred layout

- **WHEN** a structural change was deferred during launcher startup and a composer later edits a supported fader or mute
- **THEN** the control acts on the sounding layout without publishing the deferred change
- **AND** restoring the original layout makes later eligible edits available again
