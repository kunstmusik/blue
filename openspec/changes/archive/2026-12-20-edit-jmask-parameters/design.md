## Context

The existing operation covers only two generator types.

## Goals / Non-Goals

Edit typed JMask generators and modifiers as one validated history operation. Verify undo, redo, savepoint behavior and rejection without consuming redo.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Change — When a valid parameter edit commits, the edited field survives save and can be undone.

Reject — When a draft contains an invalid setting, no partial parameter edit reaches the project.

## Constitution and license review

Original Rust following the MIT-licensed Electron JMask code in packages/blue-data/src/sound-objects/jmask at 82936fce6. Preserve rust/LICENSE-blue-data-MIT in the existing GPL-3.0-or-later distribution. No new dependency, asset or helper.
