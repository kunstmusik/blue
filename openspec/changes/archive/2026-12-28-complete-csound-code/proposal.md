## Why

Csound editors complete UDOs, local variables and Blue names, but not Csound's own opcodes or the names of Blue Synth Builder widgets. Help for an opcode needs a trip to the browser. The project owner asked for full completion, with opcode information taken from the configured manual address and generated information when the manual cannot be read.

## What Changes

- Complete the opcodes of the installed Csound.
- Complete the replacement keys of the widgets in the instrument or effect being edited.
- Show the manual page of an opcode in the editor's help, read from the Csound Manual URL when the user asks for help.
- Fall back to information generated from the installed Csound.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Csound opcode and widget key completion, and manual help in the editor.

## Impact

- `apps/blue-gpui/src/csound/completion*`, `apps/blue-gpui/src/workbench/{orchestra,effects,bsb,code_repository/opcodes}`, `apps/blue-gpui/src/settings`
- `rust/crates/blue-host` for reading a manual page
- A new network request by Blue to the manual address. No new package, XML or C++ change is expected.
