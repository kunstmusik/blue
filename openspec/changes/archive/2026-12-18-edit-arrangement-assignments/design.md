# Phase 41 design

## Context

The existing instrument body editor has stable targets, but composers cannot author or reorganize the arrangement. Expose safe operations to native and WASM consumers before building the desktop controls.

## UI scope

No visible change. This phase provides the document operations for the subsequent Orchestra panel changes.

## Decisions

At `598dafeb1` the reference is `packages/blue-app/src/shared/project-editor/patch-document.ts` and the live TypeScript Arrangement model. Use the runtime assignment key independently of the public instrument ID. Mutations validate all fields and references before an infallible change. Return semantic change information and private, reversible records with exact insertion positions, identities and affected routing. Never serialize runtime keys into XML or rewind their allocation. Keep the public input limited to authorable, named fields.

Create and copy GenericInstruments. Preserve other classes and embedded opcode payloads. Use a detached, validated clipboard and reject unsafe destinations. Keep enablement separate from the instrument body. Trim edited IDs, reject collisions and guard references including mixer source channels, Tracks and automation. Prefer refusing an ambiguous change to silently redirecting it. Leave Piano Roll, tracker and Csound score references to the composer as in Electron. Match sorted Add and Renumber, restoring the original order on undo. Use portable ASCII ordering for supported names. Keep a custom mixer channel name when retargeting its association, because another route may depend on the name. The binding rejects values that JSON would otherwise silently turn into missing optional strings. Include comments and per-instrument global code in the existing combined text transaction. Preserve body-only wire calls. Keep history at the existing native owner and exercise the binding directly in Node and a browser.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later Rust code in the existing portable and app scopes. Live TypeScript provides behavioral expectations with the existing MIT data notice. No imported source, assets or changes to project execution.
