## Why

The Rust application runs project scripts only when it was started from a terminal with `--javascript` or `--java-jar`. A project opened from the Welcome screen or the File menu can never run its scripts, and the refusal is an easily missed message about launch options. The project owner asked for a permission prompt on 2026-12-23.

## What Changes

- Ask in Blue the first time a user action needs a project's scripts.
- Offer Don't Allow, Allow Once and Always Allow for This Project.
- Find the Blue Java helper without a launch option, and show and withdraw permissions in the settings.
- Replace messages that name launch options with ones that say how to allow scripts in Blue.

The launch options keep working.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: How a project receives its script permission.
- `desktop-workbench`: Permission prompt, status and settings.

## Impact

- `apps/blue-gpui/src/{project,settings,workbench,engine}`, refusal messages in `rust/crates/{blue-data,blue-host}` and tests
- No C++, XML or dependency change. A new way for the user to give an existing permission.
