# Phase 44 design

## Context

Electron exposes multi-value widgets that the Rust reader currently rejects. The editor needs the same parameter and replacement identities as the generated instrument.

## UI scope

No visible change. The portable XML and CSD paths change before a desktop surface becomes available.

## Decisions

Compare `packages/blue-data/src/instruments/blue-synth-builder` at `8ef407767` including `bsb-hslider-bank.ts`, `bsb-vslider-bank.ts`, `bsb-xy-controller.ts` and compilation replacements. Consult the Java BSB class loaders at `3ca3f4057` for historical forms. Keep class-local compatibility in the widget parser. Preserve child order, slider resolution text and values. Apply the same parser to instrument and effect resources. Use one document with typed settings and expanded control names. No editor-specific XML or opaque payloads.

## Risks and recovery

Unknown fields and unsafe shapes must fail without publishing the project. Exercise original, canonical reload and standalone resources, both orientations and values that expose rounding errors. The change can be reverted without migrating project files.

## Constitution and license review

Reviewed ownership, parity and lifecycle rules before research and after design. Original GPL-3.0-or-later work. Electron and MIT Blue data inform behavior. Existing bundled notices and license texts cover the unchanged dependencies. No imported assets or new dependencies.
