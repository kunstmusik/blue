## Why

In the macOS walkthrough the narrow Project details form wrapped p-fields onto extra lines and hid part of the five-note starter. Phase 14 gives composers a wide Csound editor while keeping the timeline visible.

## What Changes

- Open a dockable Score Object Editor beside Output for editable projects containing a GenericScore. Use Csound highlighting and horizontal scrolling to preserve note columns.
- Reopen and focus the editor on an accepted timeline or list pick. Preserve the current draft when tabs move or the choice is cancelled.

## Capabilities

### Modified Capabilities

- `project-editing` gains a docked GenericScore editor with selection and focus rules.

## Impact

This is a GPUI layout and editing change under the existing GPL scope and GPUI and Tree-sitter notices. Reuse one draft, undo history and playback owner. No project XML, portable API, host, dependency or execution changes. Other score object editors remain future work.
