## ADDED Requirements

### Requirement: Live controls and mixer gates on powered live-only audio

When Project Audio is powered in live-only fallback mode, the desktop SHALL reconcile supported manual control edits, mixer send amounts, pointer drag previews, and mixer/track mute and solo gate edits on the active engine session without stopping Project Audio or releasing held MIDI input.

#### Scenario: Live BSB and mixer edits while holding a note

- **WHEN** Project Audio is powered in live-only mode and the user holds a Virtual Keyboard note while changing a BSB control, mixer fader, or mute/solo gate
- **THEN** the updated control or gate value reaches the running engine on the same session, Project Audio stays active, and the held note continues until released

#### Scenario: Pointer drag preview on powered live-only audio

- **WHEN** the user drags a writable BSB or mixer control while live-only Project Audio is ready
- **THEN** transient previews apply live and canceling restores the committed value without adding a restart

#### Scenario: Automated parameter isolation

- **WHEN** a project contains an unrelated automated parameter (including with tempo ramps)
- **THEN** live-only Project Audio still powers on, keeps the automated parameter manual-locked, and allows editing non-automated parameters

### Requirement: Named Orchestra and Track instruments on powered live-only audio

When Project Audio is powered in live-only mode, the desktop SHALL compile enabled Track instruments and named Orchestra assignments with nonempty bodies into the active graph and route Focused Target input (Virtual Keyboard and physical MIDI) to them while keeping Direct Channel restricted to authored numeric Orchestra IDs `1..=16`.

#### Scenario: Focused named Orchestra instrument

- **WHEN** Project Audio is powered in live-only mode and the user focuses an enabled named Orchestra assignment with a nonempty body
- **THEN** Virtual Keyboard and physical MIDI notes address the named instrument and release cleanly

#### Scenario: Focused Track instrument

- **WHEN** Project Audio is powered in live-only mode and the user focuses an enabled Track instrument with a nonempty body
- **THEN** Virtual Keyboard and physical MIDI notes address its runtime instrument ID, release cleanly, and Direct Channel routing does not expose the synthetic Track ID

#### Scenario: Empty-body targets excluded

- **WHEN** an enabled Orchestra or Track instrument has no body and no BlueX7 voice
- **THEN** it is excluded from the advertised live-only input target catalog
