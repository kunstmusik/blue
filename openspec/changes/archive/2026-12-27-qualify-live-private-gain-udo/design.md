## Context

At a4997b267 the [Electron effect editor](../../../packages/blue-app/src/renderer/components/effect-editor/EffectEditorPanel.tsx) separates Interface, Code, UDO and Comments. Both it and the [interface window](../../../packages/blue-app/src/renderer/components/effect-editor/EffectInterfacePanel.tsx) pass no preset group. A library preset is outside the project effect contract. In Rust a [definition](../../../apps/blue-gpui/src/workbench/effects/definition.rs) stages opcode edits against a detached candidate. OK publishes the batch with the final definition. A body change currently misses live Mixer classification and the lane recognizer excludes all UDOs.

## Decisions

1. Accept one private classic audio-to-audio UDO with one input, a finite decimal attenuation and one output. Require direct left and right calls without extra statements. Restrict this first case to an isolated Master Post processor with no widgets, parameters, automation, other effect owners, shared definitions or authored callers. Require the gain enabled at startup. A closed private gain can still start on ordinary playback. Keep the existing reduced startup for ordinary effects. Check the original and each new candidate. Capture the private gain entry and opcode runtime keys and authored name once at startup. Both fixed and routed candidates must match those keys and name and pass the same classic mono audio signature and isolation checks. A projected rack cannot grant a new owner that authority. Bind both fixed and routed companions to unchanged stock and generated text, including same-length substitutions. Exclude dynamic and ambiguous references. Leave unsupported edits authored for replay.
2. Derive the two typed gains and reuse the current rack's generated lane implementation and receipt rules. Never install authored UDO text in the replacement instrument. Preserve ordinary CSD and the authored definition for fresh playback and disk rendering. Do not extend the engine's authority or make the initial UDO a general live dependency.
3. Keep live interface values on their independent [manual control path](../../specs/host-execution/evidence.md#phase-256b-bound-master-post-gain). This change does not hand a live writer to another parameter, admit a changed automation owner, install a delay, or claim in-pass automation handoff. Confirm that malformed or changed controls cannot enter as gain code. Keep unacknowledged candidates distinct from sounding state.
4. Exercise a sustained stereo tone through both fixed and routed racks on the paced null backend with the effect present at startup, change its UDO, undo and redo, reject unsupported work, and confirm recovery on the same pass. Compare steady level and phase and check for dropouts. Keep hardware and arbitrary UDO support open.

## UI scope

No visible change. Use the existing Edit Effect Definition modal, UDO tab, body field and Cancel and OK actions without changing layout or key handling.

## Constitution and license review

The document owns validated edits, history and derived processor values. The native host owns the pass and acknowledgements. Original implementation and fixture within the existing GPL-3.0-or-later Rust and GPUI scopes, derived from Blue's automation gain study. No additional runtime, build or packaging dependencies, platform services, Node use, copied external sources, permissions or notice changes.
