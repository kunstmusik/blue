## MODIFIED Requirements

### Requirement: Managed virtual MIDI input

The desktop SHALL bind managed notes to the active performance and never reroute a release after a target change.

#### Scenario: Play and release

- **WHEN** an eligible keyboard press is released
- **THEN** the matching voice ends and other held voices continue

#### Scenario: Decline unavailable playback

- **WHEN** project audio is unavailable
- **THEN** neither keyboard can report a successful attack or queue one for later

#### Scenario: End a performance

- **WHEN** an input owner is retired
- **THEN** pending notes cannot sound in the next performance

#### Scenario: Retire physical input

- **WHEN** the active owning project, mapping or engine run changes or All Notes Off is used
- **THEN** release affected voices and discard stale events while keeping healthy inputs available for fresh notes
- **AND** hiding the mapping panel, changing tabs or opening Settings does not disconnect devices

### Requirement: Opt-in native MIDI device adapter

Blue SHALL use midir to manage one connection per explicitly enabled source at application scope on macOS, Linux and Windows. Only the active project with eligible audio and routing may receive notes.

#### Scenario: Open the panel

- **WHEN** the user opens MIDI Mapping or Virtual Keyboard
- **THEN** both expose the same project routing and neither owns device lifetime

#### Scenario: Lose a device

- **WHEN** loss, callback overflow or a worker failure is detected
- **THEN** release affected voices, reject late packets and show an actionable state without ending unrelated healthy connections

#### Scenario: Unqualified backend

- **WHEN** input is unavailable on a target or a native failure prevents safe delivery
- **THEN** show a limitation and refuse the affected connection

#### Scenario: Inspect input

- **WHEN** the composer checks the transport without either panel open
- **THEN** show activity, device state and access to target information and MIDI settings without relying on color alone
- **AND** on compact layouts below 420 logical units keep MIDI settings and mapping accessible from the menus when the indicator is hidden

#### Scenario: Identify the correct device and route

- **WHEN** identical device labels, device loss or live instrument renumbering complicate routing
- **THEN** the monitor and Settings agree on the displayed identities of approved inputs
- **AND** the ready project's advertised channels agree with the channels admitted for new notes

### Requirement: Remember MIDI device choices

Blue SHALL open enabled devices on Apply and subsequent launches independently of Project Audio. Only explicit opt-in may authorize a new device. Preserve prior enabled startup grants and ignore old default eligibility as authority.

#### Scenario: Disabled input

- **WHEN** a user commits a disabled input
- **THEN** the active source releases any held notes and cannot reopen until enabled

#### Scenario: Reconnect

- **WHEN** a saved device becomes available on a fresh scan
- **THEN** allow reconnection for a unique approved match and report ambiguous, changed or unavailable devices without silently substituting one

#### Scenario: Invalidate pending restoration

- **WHEN** an earlier scan or connection finishes after settings or ownership changed
- **THEN** only current approved choices can deliver packets to the current qualified route

#### Scenario: Restore selected inputs once

- **WHEN** Blue starts with enabled devices
- **THEN** open one connection per approved match across all windows without waiting for a panel or audio

#### Scenario: Protect source consent

- **WHEN** an ID is duplicated, the approved name changed or no reliable label is available
- **THEN** do not automatically authorize that device

#### Scenario: Choose manual discovery instead

- **WHEN** the user requests Rescan
- **THEN** refresh discovery without cancelling automatic connection, losing edits or restarting healthy devices

#### Scenario: Keep manual defaults

- **WHEN** running a package probe or launching without explicit device choices
- **THEN** do not start automatic device discovery or connection
