## MODIFIED Requirements

### Requirement: Document-scoped project load messages

The desktop SHALL show a single transient warning toast with the compatibility warning count on a successful load and offer View Messages to reveal a separately copyable Project Messages view in Output. It SHALL preserve these warnings for the loaded document independently of engine text, notices and generation diagnostics.

#### Scenario: Migrated or recovered project

- **WHEN** a project or accepted recovery copy loads with compatibility warnings
- **THEN** the owning window displays the count without taking focus, resizing the workspace or opening Output automatically
- **AND** View Messages reveals the warnings with their diagnostic details

#### Scenario: Toast expires

- **WHEN** the warning notification expires or is dismissed
- **THEN** the Score stays in place and the warnings and their count remain available in Output
- **AND** ordinary edits, zoom and layout changes do not repeat the notification

#### Scenario: Independent logs

- **WHEN** the user clears the engine log or new output and generation errors arrive
- **THEN** Project Messages remains available and copying it includes only the load warnings
- **AND** copying the engine log excludes those warnings

#### Scenario: Replacement and failure

- **WHEN** a clean project loads, a revert succeeds or another project opens in a separate window
- **THEN** each document shows only its own warnings and stale actions cannot reveal previous results
- **AND** a failed or cancelled replacement keeps the existing document's messages intact without treating errors as successful load warnings
