## Context and constraints

Java Blue `3ca3f40579c48a023299a68130d8ab6b9e950974`, `blue-core/.../orchestra/GenericInstrument.java`, retains the body as `instrumentText`, separate from global orchestra, global score and opcode definitions. Compare the live TypeScript `generic-instrument.ts` and Electron `GenericInstrumentEditor.tsx` at `d88265794`. Only the instrument body is editable in this phase. Existing readers, migrations, canonical writers and generation rules remain authoritative.

Constitution and provenance reviewed before research and after design. Original GPL-3.0-or-later implementation with the existing Blue data MIT and GPUI notices. No third-party code or dependencies added. The Rust model remains portable and the desktop owns the session, engine and disk. Never compile or execute a draft implicitly in a host runtime.

## Decisions and transitions

- Walk assignments in source order and distinguish stable target IDs from display names and arrangement labels. The identity domain must be separate from score IDs. The list includes disabled instruments and unsupported editor types. Only authored GenericInstrument bodies carry editable text.
- A combined patch includes the instrument ID and text alongside optional score text and title. Validate the entire request before mutation, return a full inverse at the new revision and preserve untouched fields. Older JSON payloads omit the new optional field.
- One draft captures the current document revision and selections. Switching tabs retains drafts. A change of target requires Apply, Discard or Cancel if edits are pending. A stale confirmation cannot replace a newer draft. Save and close checks include the instrument. A successful combined commit enters one labelled history step and invalidates old playback. Undo and redo reconcile the same selections and regenerate eligible previews.
- The new Orchestra tab uses a Csound body editor and an arrangement selector. Editing names, globals, assignment routing and specialized instruments is outside this phase. The text editor does not establish compilation success or grant permission to execute scripts.

## Verification

Run atomic native tests and the JS binding tests. Compare XML and CSD for a combined edit against TypeScript on Rust and both WASM hosts. Check GPUI selection, cancellation, commit, undo, redo, save/reopen, playback and zoom. Validate the desktop bundle, OpenSpec and workspace before archiving.
