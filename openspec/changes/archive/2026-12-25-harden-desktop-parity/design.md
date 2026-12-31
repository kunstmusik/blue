## Context

Rust is the canonical desktop design. Use the Electron betas to check compatibility with existing content and familiar workflows. Document intentional differences when Rust can preserve data or handle an interaction more reliably.

The baseline is the review of f45e822ea..0fd4dfe00. Changes are grouped by resource owner so each can be reviewed and reverted independently.

## Decisions

1. Keep private preferences separate from Electron. Preserve shared library schema and revisions. Check example destinations immediately before publication and expose failed migrations. Compare XML normalization with the live Electron codec.
2. Resolve mixer owners as the compiler does and validate the surviving graph before applying one reversible operation.
3. Separate requested playback changes from acknowledged graph revisions. Fence launches, keep Stop independent, preserve compatible MIDI sessions and serialize pause state.
4. Keep process ownership through drain and cancellation. Validate fixed-width audio before publication, preserve foreign replacement files and traverse all playable media placements.
5. Verify the SQLite boundary through independent clients on temporary profiles.
6. Settle drafts before resizing. Track user navigation separately from programmatic scrolling. Scope stale geometry checks to the window key and reset generation.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx`, `packages/blue-app/src/main/clip-playback.ts` and `packages/blue-app/src/main/program-settings-store.ts`.
- Revision: `0fd4dfe00`
- Capture baseline: dark 1200×768, 100%, 2× Score from the window persistence comparison. Check the layer header, 12-point handle, time ruler and transport at constrained sizes too. Keep native controls and existing theme icons.

## Constitution and license review

Use original code in the existing GPL and MIT scopes. No new Node runtime, project grants, copied dependencies or XML schema. Existing test tooling may load the live TypeScript reference. Prefer standard library file and process ownership. Native handling stays in blue-host when the standard library cannot expose process trees or file identity. Test on disposable profiles and synthetic children, qualify OS behavior separately from simulated results.
