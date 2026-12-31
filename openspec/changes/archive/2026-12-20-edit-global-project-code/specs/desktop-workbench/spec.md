## ADDED Requirements

### Requirement: Project code panes

The workbench SHALL expose project Tables, Global Orchestra and Global Score as on-demand editors with separate shortcuts.

#### Scenario: Reveal code

- **WHEN** a user invokes a code shortcut or menu entry
- **THEN** the project’s single owning pane is opened or focused

#### Scenario: Protect a draft

- **WHEN** the user saves, undoes or moves a code editor
- **THEN** pending text is handled through the project draft contract without silent loss
