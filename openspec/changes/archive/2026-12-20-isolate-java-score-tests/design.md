## Context

The note preview should use the selected object and a project-specific interpreter grant.

## Goals / Non-Goals

Evaluate only the selected Python or Clojure object and its enabled On Load in an authorized Java Test session. Start fresh per invocation and retire on completion, cancellation or failure.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use the existing project-scoped blue-host Java helper, including managed pipes and cancellation. Electron initializes more project state. The selected-object boundary prevents unrelated code execution. Keep external commands and audio unavailable.

## Risks / Trade-offs

Isolation — When a selected script is tested twice, each invocation owns a fresh interpreter and unrelated project code stays dormant.

Denied — When a project has no Java grant, no helper starts and Test provides a diagnostic.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
