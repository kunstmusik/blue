## ADDED Requirements

### Requirement: Route Track header focus independently of child controls

Focused MIDI routing SHALL distinguish Track header selection, explicit instrument focus and independent child controls.

#### Scenario: Independent focus

- **WHEN** a primary press extends the layer selection to another Track header
- **THEN** the range follows layer rules and future focused MIDI input targets that Track

#### Scenario: Child controls

- **WHEN** a different Track’s mute, solo, automation or resize control is operated
- **THEN** the control works without taking MIDI focus, while the instrument button retains its explicit focus action

#### Scenario: Held notes

- **WHEN** focus changes between note-on and note-off
- **THEN** the original voice is released and no extra project edit is recorded for focus
