# Phase 45 design

## Context

An instrument control must change both its authored value and the correct fixed parameter, without changing the target on sort, consuming a redo on failure or overwriting automation.

## UI scope

No visible change. This change adds portable document operations and detached control data for the subsequent desktop editor. The wire additions are optional for existing callers.

## Decisions

Use `packages/blue-data/src/instruments/blue-synth-builder.ts` and the widget classes at `8ef407767` as the value and preset reference. The JS and WASM consumers share the existing arrangement command and receive a detached query for the individual interface. Identify an assignment by its document key, and its widget by the identity assigned by the common loader. Keep derived dimensions out of XML. Group and control descriptions are independent of GPUI and an owning panel. Reuse this projection and value logic for effects when an effect owner exists.

Edits validate the current document and revision before resolving controls. Use a prepared copy of the affected builder so a failed compound operation leaves the original untouched. Swap it through an opaque arrangement history record. Preserve the identity and line data of fixed parameters. Reject changes that would write enabled automation or silently target an ambiguous binding. Preset recall includes the root selection and modified flag. Preset management, the interface designer, instrument text editing and live channel writes are separate work.

## Risks and recovery

Compound values and presets can have a valid first member and an invalid later member. Verify no partial publication. Check old documents for authored versus effective values and test ordinary edits and a rejected replay after a history branch. Existing XML and playback ownership remain unchanged.

## Constitution and license review

Reviewed ownership, parity and lifecycle rules before research and after design. Original GPL-3.0-or-later work. Electron and MIT Blue data inform behavior. Existing bundled notices and license texts cover the unchanged dependencies. No imported assets or new dependencies.
