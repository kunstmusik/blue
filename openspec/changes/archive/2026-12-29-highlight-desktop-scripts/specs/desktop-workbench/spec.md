## ADDED Requirements

### Requirement: Desktop script highlighting

The desktop SHALL color JavaScript and Python source using the field's declared language independently of execution grants. It SHALL retain the source, focus, selection, draft, undo, dirty state and project XML when applying presentation alone.

#### Scenario: Author a script

- **WHEN** a composer opens or edits a typed Score script, library draft, Python note processor, Orchestra or Track instrument body, Blue Live script cell, Machine Script field or explicitly tagged External source in a dock or detached frame
- **THEN** the editor colors the appropriate JavaScript or Python tokens as text changes, including incomplete and Unicode input, without running source or requesting a grant

#### Scenario: Change source languages

- **WHEN** the author changes the selected target, language or mode
- **THEN** the active field uses the new grammar without carrying stale colors, retains Csound completion and snippet routing only where applicable, and keeps comments, command lines, console transcripts and unrecognized language fields plain

#### Scenario: Open a legacy External object

- **WHEN** an External object omits its syntaxType
- **THEN** use the model's Python default while leaving execution permissions and the separate command line untouched
