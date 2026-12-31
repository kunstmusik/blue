## 1. Permission

- [x] 1.1 Ask in Blue before the first edit or playback call and apply the three choices.
- [x] 1.2 Show and withdraw permissions in the MCP settings.

## 2. Tools

- [x] 2.1 Add the four editing tools as undoable operations.
- [x] 2.2 Add `transport_play` and `transport_stop`.
- [x] 2.3 Add `render_to_disk` for new files only.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 3.2 Visual — Compare matched Electron and GPUI screenshots of the MCP settings, and the prompt with existing GPUI prompts.
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial security review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the OSC and MCP row in `openspec/electron-parity.md`.
