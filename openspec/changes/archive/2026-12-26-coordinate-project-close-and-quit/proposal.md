## Why

Dirty projects only offer Cancel and Discard, and Quit can open several decisions together. Closing the final project via File should leave Blue ready to open another project.

## What Changes

Offer Save, Don't Save and Cancel on dirty project close. Serialize decisions by project owner during Quit and return to Welcome after File closes the last project.

## Capabilities

### Modified Capabilities

- `desktop-workbench` governs window, project and application lifetime.

## Impact

GPUI Workbench, project prompts, save continuations and document window content. No project format, runtime or dependency changes.
