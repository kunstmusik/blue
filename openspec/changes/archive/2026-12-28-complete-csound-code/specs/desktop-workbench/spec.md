## ADDED Requirements

### Requirement: Opcode and widget key completion

Csound editors SHALL complete the opcodes of the installed Csound and the replacement keys of the widgets that belong to the edited instrument or effect. Completion SHALL NOT wait for Csound or the network.

#### Scenario: Opcode

- **WHEN** a user types the start of an opcode name and accepts a row
- **THEN** the opcode name replaces the typed text in one undoable step

#### Scenario: Csound cannot be asked

- **WHEN** no opcode list has been read from Csound
- **THEN** the bundled opcode names are offered

#### Scenario: Widget key

- **WHEN** a user types `<` in the code of an instrument or effect with widgets
- **THEN** the keys that code generation replaces for its own widgets are offered, and no other owner's keys

#### Scenario: Less-than sign

- **WHEN** `<` compares two values
- **THEN** no widget key is offered

### Requirement: Opcode help from the manual

Help for an opcode SHALL show its manual page from the configured manual address, or information generated from the installed Csound when the page cannot be read. Blue SHALL request a page only when the user asks for help on that opcode.

#### Scenario: Page available

- **WHEN** a user asks for help on an opcode with a known page
- **THEN** the page's text appears in the editor's help without scripts, images or embedded content

#### Scenario: Page unavailable

- **WHEN** the page is missing, too large, slow or cannot be reached
- **THEN** the generated information appears and typing continues without delay

#### Scenario: Typing

- **WHEN** a user types or moves through the completion list
- **THEN** no request is sent

#### Scenario: Requests turned off

- **WHEN** the user turns off reading help from the manual
- **THEN** help shows generated information and no request is sent

#### Scenario: Late page

- **WHEN** a page arrives after the text, focus or manual address changed
- **THEN** the editor shows nothing for it
