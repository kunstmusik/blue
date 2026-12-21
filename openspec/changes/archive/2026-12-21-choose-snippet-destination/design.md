## Context

Selection capture currently creates a root entry in the full repository tree. Electron lets the author choose the group and review the text first.

## Goals / Non-Goals

Open a dedicated editable name, group and code form for a selection, and save one snippet through the existing revision-checked profile. Preserve drafts through conflicts, input composition and cancellation, block native and detached teardown while a form is active, and test group replacement.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/code-repository/AddToCodeRepositoryDialog.tsx at d27b111ac. Use matching offline screenshots from Global Orchestra at 1200×768 / 100% zoom and 900×650 / 120% zoom. Inspect title, label, group dropdown, code editor and footer.

## Decisions

Use the existing native modal and repository worker. Keep explicit confirmation on discard. Keep project history and insertion independent.

## Risks / Trade-offs

Capture — When a composer selects code and invokes Add to Code Repository, the exact selection seeds the form and its editor remains unchanged.

Stale destination — When the saved repository changes before publication, the draft remains available and group identity must be confirmed before reusing a non-root destination.

Close — When a project close would destroy an active form, the owner keeps the draft until the form is resolved.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
