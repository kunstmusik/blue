## ADDED Requirements

### Requirement: Optional Jython user library

Program Settings SHALL accept a full user Python library folder or an empty value. Desktop projects SHALL capture the applied choice on activation and pass it only to authorized Java sessions, preserving the helper's packaged module precedence.

#### Scenario: Apply and activate

- **WHEN** a user applies a folder and opens, reverts or recovers a project
- **THEN** no script starts or gains permission from the preference and an already active unrelated project retains its previous choice

#### Scenario: Import in a trusted project

- **WHEN** an authorized Jython session imports a personal module or a module also present under packaged pythonLib/blue
- **THEN** the personal module is available and the packaged module wins a name conflict

#### Scenario: Cancel or fail

- **WHEN** a user cancels the preference draft, cancels execution before initialization or supplies a missing folder
- **THEN** cancellation preserves the saved preference or prevents launch respectively, and the missing folder produces an actionable diagnostic without creating it
