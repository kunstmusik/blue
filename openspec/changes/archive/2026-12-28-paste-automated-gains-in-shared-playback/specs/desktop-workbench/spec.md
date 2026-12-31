## ADDED Requirements

### Requirement: Paste an automated Master gain during qualified shared playback

The desktop SHALL deliver an eligible automated Master Post gain on its matching shared launcher only for an explicit paste or eligible redo and SHALL preserve the prior confirmed mix on refusal.

#### Scenario: Paste while a shared voice is sounding

- **WHEN** the composer pastes a compatible gain into the otherwise unchanged shared routing graph
- **THEN** the confirmed gain follows the project beat on the same performer
- **AND** Undo retires it and an eligible Redo follows the current project beat

#### Scenario: A different session or edit intervenes

- **WHEN** a stale or incompatible edit or completion reaches the desktop
- **THEN** the desktop cannot borrow the shared writer for ordinary playback, manual control or another project
- **AND** an unrelated edit cannot replay a refused paste

#### Scenario: Restore the confirmed gain after an unsupported edit

- **WHEN** the composer undoes a deferred bypass or topology edit back to the installed gain
- **THEN** the exact current receipt can clear the refusal without publishing another writer
- **AND** Undo of the paste can still retire the original gain

#### Scenario: Mute and reopen during a paste

- **WHEN** a switch is queued behind an automated shared paste
- **THEN** the confirmed gain can be muted and reopened without replacing its writer
- **AND** a refused paste permits a safe closure but cannot authorize reopening or retry

#### Scenario: A different pass replaces the original before acknowledgement

- **WHEN** a request or reply belongs to a retired routing layout
- **THEN** it neither publishes a new gain nor changes the replacement session's recorded rack, switches or graph
