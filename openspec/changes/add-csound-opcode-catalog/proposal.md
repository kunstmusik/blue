## Why

Electron offers Open Manual for the opcode at the caret and an Opcodes insertion menu in its Csound editor. GPUI has neither. Electron's list is fixed when its editor package is built. It misses 372 names that the installed Csound 7.1.0 reports and includes 62 that Csound does not report. The work was split from `expand-repl-bindings-and-csound-tools`.

## What Changes

- Add an opcode listing to the Csound probe in Blue Engine. It reports the opcodes of the Csound library that Blue uses.
- Add a small table of opcode names, categories and manual page names for grouping and manual lookup.
- Add the Opcodes insertion menu, which inserts an opcode with its argument types.
- Add Open Manual for the opcode at the caret and a setting for the address of the Csound manual.

The project owner approved this design on 2026-12-23, including the C++ addition to the probe.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Editor menu entries and the manual address setting.
- `host-execution`: Opcode listing from the installed Csound.

## Impact

- `native/blue-engine/src/{main.cpp,protocol}`, its tests and README
- `rust/crates/blue-host/src/engine`, `apps/blue-gpui/src/{workbench/code_repository,about,settings}`
- One data file, third-party notices and packaging checks
- No XML, runtime dependency or Electron change
