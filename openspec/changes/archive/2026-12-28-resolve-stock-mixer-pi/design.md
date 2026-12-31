## Context

Compare packages/blue-app/src/main/live-mixer-macros.integration.test.ts. Electron tests an unshadowed value, a numeric option and a source definition overriding an option. native/blue-engine/src/csound/StockColdMixer.cpp already resolves tokens from the running engine before preparing its reusable instrument. Rust project text does not control launch options.

## Decisions

First isolate the unshadowed case. Require a plain stereo effect with no widgets, parameters or embedded opcodes. Only the left input multiplied by the stock M_PI token and the dry right input qualify at Master Pre. Restrict the initial empty ordered pass and the current sources. Emit fixed code for the two lanes and use existing preparation, identity, retirement and receipt handling. Reject arbitrary preprocessing and changed or unproven global definitions. Do not widen the plain scalar parser, startup admission, shared profile or delay qualification.

## Risks and verification

Confirm both channels at the first adopted frame, all fade samples and settled sound through removal and Undo. Check refusal without a publication and recovery. Separate the native stock resolver tests for overrides from the Rust project path. Follow up source overrides, panning and a second independent owner separately. Roll back by removing just this qualification path.

## UI scope

No visible change. Exercise existing Mixer history and publication. No new desktop command.

## Constitution and license review

Original Rust in existing scopes using the current engine. No third-party code, dependency, packaging, platform service, Node, file or execution permission change.
