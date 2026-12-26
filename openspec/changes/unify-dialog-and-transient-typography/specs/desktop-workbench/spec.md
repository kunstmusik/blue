## ADDED Requirements

### Requirement: Dialog and transient text hierarchy

Application dialogs SHALL render ordinary content at Body 13/16 and major titles at Title 2 17/22 Regular or Bold. Only Headline SHALL require Bold. Transient surfaces SHALL resolve the role for their content independently of the launcher.

#### Scenario: Open a permission or confirmation dialog

- **WHEN** a long message wraps in a constrained window
- **THEN** the dialog keeps its accessible name, title, complete message and reachable actions, and Escape retains the established cancel behavior

#### Scenario: Change temporary content

- **WHEN** a user encounters a loading or error message, drag preview, tooltip, notification, completion or dropdown
- **THEN** ordinary text uses Body, secondary hints use Callout, code preserves its monospaced family and focus and pointer targets stay aligned
