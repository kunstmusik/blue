## Why

A performer needs to evaluate a selection without rewriting the project or starting a second runtime.

## What Changes

- Handle explicit evaluation in Global Orchestra, Global Score and Blue Live code with selected text, line or contextual orchestra block semantics.
- Qualify dispatch, empty and composing input, Power state, changed owners and late replies. Keep unrelated editors and Apply independent.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Explicit Csound editor evaluation.

## Impact

Dispatch immutable source captured from a focused editor through a bounded project input queue tied to its epoch. No implicit execution on load or focus. Loss of a confirmed reply cannot trigger a retry. Use controlled fixtures only.
