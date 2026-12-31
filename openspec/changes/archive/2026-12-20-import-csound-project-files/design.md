## Context

Bring examples and existing Csound work into an editable Blue project while protecting original files. Allow deliberate reversion to the on-disk project.

## Goals / Non-Goals

Support factory examples and import a CSD or a paired orchestra and score. Exercise cancellation, stale confirmations, relative media, failure to load, saving and reopening. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/main/application-menu.ts` at `839d3a2d4`. Captured the shared launcher study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The File menu puts examples and imports after Open and Revert before Save. The native chooser and confirmation stay outside renderer screenshots. Mirror main.ts and open-example-project-flow.ts.

## Decisions

Open independent untitled drafts and retain the source directory for relative media. Stage only allowlisted examples and their assets with notices. Reject ambiguous orchestra extraction, unsafe expansions and unsupported numeric forms. Revert uses a fresh validated session and discards the prior history only on confirmation.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
