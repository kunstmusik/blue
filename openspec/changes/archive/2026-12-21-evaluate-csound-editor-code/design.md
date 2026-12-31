## Context

A performer needs to evaluate a selection without rewriting the project or starting a second runtime.

## Goals / Non-Goals

Handle explicit evaluation in Global Orchestra, Global Score and Blue Live code with selected text, line or contextual orchestra block semantics. Qualify dispatch, empty and composing input, Power state, changed owners and late replies. Keep unrelated editors and Apply independent.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-evaluation.ts, GlobalOrchestraPanel.tsx, GlobalScorePanel.tsx and blue-live/LiveCodeTab.tsx at 1884a4ee0. Compare keyboard behavior and dark macOS screenshots of code in the dock at 1200×768 at 100% zoom and 900×650 at 120% zoom on a 2× display. Record differences in editor presentation, snippet selection and evaluation feedback.

## Decisions

Dispatch immutable source captured from a focused editor through a bounded project input queue tied to its epoch. No implicit execution on load or focus. Loss of a confirmed reply cannot trigger a retry. Use controlled fixtures only.

## Risks / Trade-offs

Selection — When the editor has a nonblank selection and the project has a ready session, an explicit shortcut queues exactly that text with the correct language.

No selection — When the caret is in an orchestra definition or score event, the editor uses the matching block or current line.

Unavailable — When a session is stale or unavailable, the edit remains intact and the request cannot start a session or reach another project.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
