# Phase 60 — New effects and project clipboard

## Context

Existing Phase 56 drafts require a real insert. An empty chain has no entry key. Phase 57 supplies the missing destination address. Reuse the editor without inserting a provisional project object.

## Goals / Non-Goals

Support creation and project-local effect transfer, including between two strips and Pre and Post. Electron also shares a Library clipboard. Keep that separate until the library has an owner in GPUI. Send transfer lands in Phase 62.

## Electron UI reference

The live reference was Electron at `75bf3afbd` with the same app and data sources as `a4abb4b42`. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

Follow `packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx`, `ChannelStrip.tsx` and `packages/blue-app/src/renderer/components/effect-editor/EffectEditorPanel.tsx`. The Bus Pre menu starts with Add New Effect, then Add Send. On Master Pre the selected Gain has Duplicate, Cut, Copy, Paste and Remove below the editor commands. The dark menu is about 176 px wide. The 88vw × 82vh New Effect dialog opens with name, In, Out and Style above Interface, Code, UDO and Comments, Edit Mode on, Cancel and OK at lower right. Follow Phase 56’s constrained-height and read-only UDO decisions.

## Decisions

1. Capture project, revision, strip key, tap and owning frame at invocation. A detached candidate starts as New Effect, enabled, two inputs and two outputs, Modern, empty code, comments, controls and local opcodes. Use explicit defaults from `packages/blue-data/src/mixer/effect.ts`. Leave the legacy XML style fallback intact. Reuse the BSB designer with a draft-only identity. OK validates and appends once. Cancel, invalid ports or a stale destination cannot allocate a live slot.

2. Place a detached, typed buffer under the project owner shared by Mixer presentations. It survives selection, source mutation and undo within that document and expires on replacement or close. Copy has no history. Prepare Cut as a removal subject to the existing reference and draft guards. Publish its clipboard snapshot only on success. Keep any previous buffer on failure.

3. On Duplicate insert immediately after the source. Paste after selection in the addressed chain or append to that chain when empty or unselected. Revalidate payload, slot and address at publication. Keep internal widget, parameter, opcode and substitution references coherent within each copy. Copy values, curves and activation following the TypeScript deep copy, without moving score assignments. Allocate fresh entries and parameter IDs against every owner and orphan assignment. Use the existing BSB ID policy for nested clones.

4. Use an authorable transfer format with the same validation as other portable operations. Reject internal restore records and unchecked XML. Validate XML depth at the destination using `effect_xml_path` and `validate_design_depth`. Track list wrappers can push a valid Master effect over the limit. Carry a stable key for each live subchannel dropdown target or reject a stale paste if its provenance cannot be verified. Only a trusted history inverse can restore exact old keys. Reconcile selection and performance frames by entry key on cut, undo, redo and failed publication.

5. Keep public removal guards for enabled automation, retained points and external assignments. The existing Restore path can return a public RemoveEntry action. Undoing an insertion via that action would reject a copied curve. Use a private linear-history inverse for exact keyed detachment and reinsertion. Refuse the inverse on the public wire or a foreign branch.

## Risks / Trade-offs

Aliasing can sound correct until one copy changes. Edit copied widgets and local code independently, compare both snapshots, reload, and render a signal through both taps. Guard same-name local opcode collisions and the rejection path when a cut would orphan automation.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
