## ADDED Requirements

### Requirement: Embedded CSD object retention

The Score and standalone XML readers MUST accept the Electron CSDSoundObject type in short and blue.soundObject qualified form, retain the complete typed text and shared fields, and write the canonical short type. They MUST NOT execute embedded content as part of loading.

#### Scenario: Inert object with authored text

- **WHEN** a project or resource contains an embedded CSD with significant whitespace or escaped XML
- **THEN** saving and reloading preserves its text, timing and supported references, without granting execution. An active object requiring unsupported compilation reports a diagnostic.

#### Scenario: Removing an imported object

- **WHEN** a standalone or independent shared copy is placed and the project is reopened
- **THEN** the user can copy, remove, undo and redo that placement while its stored text and processor chain stay out of unsupported editors.

#### Scenario: Malformed payload

- **WHEN** a duplicate, nested or unknown payload field is encountered or either NOT_SUPPORTED timing sentinel occurs with or without a repeat point
- **THEN** reject the input with a source diagnostic and preserve the active document.
