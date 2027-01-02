## ADDED Requirements

### Requirement: Dialog and transient text hierarchy

Application dialogs SHALL render ordinary content at Body 13/16 and major titles at Title 2 17/22 Regular or Bold. When Kit requires a plain title to name the modal, the built-in title metrics MAY apply to that single slot. Only Headline SHALL require Bold. Transient surfaces SHALL resolve the role for their content independently of the launcher.

#### Scenario: Open a permission or confirmation dialog

- **WHEN** a long message wraps in a constrained window
- **THEN** the dialog keeps its accessible name, title, complete message and reachable actions, and Escape retains the established cancel behavior

#### Scenario: Inspect a permission request at high zoom

- **WHEN** a script or MCP permission request is taller than the available dialog body
- **THEN** each message exposes its displayed text to assistive technology and scrolling reaches the last wrapped line above the actions
- **AND** refusal retains initial focus and Escape cancels the request

#### Scenario: Retain an accessible modal name

- **WHEN** a form uses Kit's plain title for accessibility
- **THEN** the outer dialog has that name and the form displays the title once without duplicating a content heading

#### Scenario: Identify service sections in Settings

- **WHEN** Settings displays the MCP or OSC page
- **THEN** each service subheading exposes its visible text as its accessible name on a single level-two heading
- **AND** inspecting those headings requires no running service or project permission

#### Scenario: Change temporary content

- **WHEN** a user encounters a loading or error message, drag preview, tooltip, notification, completion or dropdown
- **THEN** ordinary text uses Body, secondary hints use Callout, code preserves its monospaced family and focus and pointer targets stay aligned
