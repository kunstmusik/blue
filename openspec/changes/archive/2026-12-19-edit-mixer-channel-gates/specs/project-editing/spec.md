## ADDED Requirements

### Requirement: Stable mixer channel targets

Each source, return and Master SHALL have a stable key scoped to one open document. Mixer operations SHALL validate document, revision, target kind and identity before changing project data.

#### Scenario: Two similar strips

- **WHEN** an edit addresses one of two identically captioned strips and history replays it
- **THEN** the key selects the same strip and its entries throughout, and no runtime key is written to XML

#### Scenario: Obsolete target

- **WHEN** a command refers to another document, a removed strip, a reused label or a stale revision
- **THEN** it fails without advancing revision, changing an entry, disturbing redo or stopping playback

### Requirement: Mixer gates and linked score state

Mute and solo SHALL preserve independent event flags. A linked Audio track and the corresponding mixer strip SHALL edit the same mixer state. Master supports mute only.

#### Scenario: Linked and unlinked tracks

- **WHEN** a channel is muted from Mixer and then unmuted from its linked Audio header
- **THEN** both views agree after each edit, undo, redo and reload, while an unlinked Audio header remains inactive and Event flags survive

#### Scenario: Solo return

- **WHEN** an enabled send feeds a soloed, unmuted return while the source also goes dry to Master
- **THEN** the send remains audible and the excluded direct output stays closed. Explicit mute takes precedence without clearing solo

#### Scenario: Master and bypass

- **WHEN** a command includes Master solo or the user operates a gate with Mixer bypassed
- **THEN** the unsupported gate edit makes no partial change. Master mute on an enabled mixer silences the output

### Requirement: Linked mixer groups and tail time

A group rename SHALL change the associated score group and mixer list atomically. Extra render time SHALL accept finite nonnegative score beats and preserve fractional values.

#### Scenario: Disjoint old names

- **WHEN** a uniquely linked group is renamed and then undone
- **THEN** both old names return exactly, even when they differed, and another group with the same caption remains unchanged. Blank names and the trimmed literal `null` cannot become new names

#### Scenario: Duration and rejection

- **WHEN** a tail of 0.75 beats at 120 BPM is accepted, followed by a negative or nonfinite value
- **THEN** the valid duration survives save and reload and extends the enabled render by 0.375 seconds. The invalid request creates no history
