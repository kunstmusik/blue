## 1. Desktop document and storage

- [x] 1.1 Add the editable untitled starter in apps/blue-gpui and test its canonical XML and CSD without audio or scripts.
- [x] 1.2 Implement first save and Save As in history.rs and project.rs, covering collisions, checkpoints, undo, redo, failed edits and playback invalidation.

## 2. Workbench and delivery

- [x] 2.1 Integrate File menus, shortcuts and native pickers in the GPUI shell. Test independent windows, cancellation, stale responses and close guards with pnpm rust:ui:test.
- [x] 2.2 Record platform checks, references and limits in desktop documentation, run formatting, Clippy, build and pnpm spec:check and resolve precommit review findings.
