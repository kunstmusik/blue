## ADDED Requirements

### Requirement: Explicit audio folder choice for desktop projects

The workbench SHALL offer optional local audio folder access when a saved editable project opens with repairable audio references and no grant. It SHALL wait for recovery and temporary CSD review, validate the selected folder, and keep authorization confined to the current project session and separate from script permissions.

#### Scenario: Open a project with moved recordings

- **WHEN** a composer opens a project through File without launch grants and chooses a valid audio folder
- **THEN** Blue checks references under that folder and offers the existing undoable repair for unresolved paths only

#### Scenario: Skip or retry audio access

- **WHEN** the composer declines access, cancels the folder choice or selects an inaccessible folder
- **THEN** Blue leaves the project editable without a grant, reports a failed selection and allows retry from Missing Audio Assets

#### Scenario: Unsaved recovery and stale choices

- **WHEN** an unsaved recovery copy opens or a pending choice belongs to a closed, replaced, retargeted or changed project
- **THEN** Blue neither infers nor installs audio access and opens no stale repair dialog
