## 1. Host

- [ ] 1.1 Remember preferred ports and fall back to a free MCP port.
- [ ] 1.2 Add `get_instrument` and `generate_csd` and compare them with Electron.
- [ ] 1.3 Add the read-only project resources.
- [ ] 1.4 Accept OSC from other computers while the OSC setting is on.

## 2. Settings

- [ ] 2.1 Show the port in use and copy client configurations.
- [ ] 2.2 Add the OSC setting and start OSC with the application while it is on.
- [ ] 2.3 Add the MCP setting and start MCP with the application while it is on.
- [ ] 2.4 Keep the MCP access key in the system credential store and add Rotate.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance`.
- [ ] 3.2 Visual — Compare matched Electron and GPUI captures of the MCP and OSC settings.
- [ ] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 3.4 Review — Obtain an independent adversarial security review, resolve findings and rerun affected tests.
- [ ] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the OSC and MCP row in `openspec/electron-parity.md`.
