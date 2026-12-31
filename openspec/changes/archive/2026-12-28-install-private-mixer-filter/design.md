## Context

Electron's packages/blue-app/src/main/live-mixer-playback.integration.test.ts (libraryDependency and filter) exercises a local Classic a/ak butterlp opcode with additional controls. Separate the primitive from the control, file and macro contracts. Rust already lowers a constrained gain UDO and owns delay memory by processor identity.

## Decisions

Start from an independent ordinary stereo Score pass with ordered routing and an empty startup rack. Fixed routing has no ordered processor bank. Desktop profile selection for one unused Subchannel is tracked separately in Phase 308b. Admit one Classic a/ak definition with aInput, kCutoff xin, aWet butterlp aInput, kCutoff and xout aWet. Use exactly aout1 Name ain1, 800 (or another validated positive literal below Nyquist) and aout2 = ain2. Require unambiguous local ownership, stable effect and opcode identity, unchanged sample and block layout, and no other controls or dependencies. Do not interpolate project code or names into the cold program. Generate a private Instr using the typed coefficient. Route through stateful ownership and confirmed receipts, avoiding scalar gain replacement and numeric preview. Reject changed bodies and conflicting identities until removed or restarted. Keep previous audio on refusal. Use the existing ordered bank, release and capacity accounting.

## Risks and verification

Test extra text, unsupported inputs, aliasing, malformed numbers, shared startup and stale layout. Observe the actual low-pass response against the dry right channel, installation, rejected change, removal and fresh restoration using silent capture. Check desktop projection and existing gain and delay behavior. Roll back this qualification independently if any bypass, retirement or dependency check fails. No new project mutations, permissions, serialized forms or engine protocol.

## UI scope

No visible change. Existing Paste, Undo, Redo and Mixer status paths remain in place.

## Constitution and license review

Original Rust changes and controlled test fixtures in the existing Rust license scope. Electron is a behavioral reference. No new runtime, build, packaging or Node dependencies. Keep hardware and platform qualification separate.
