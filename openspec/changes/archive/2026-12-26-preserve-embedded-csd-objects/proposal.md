## Why

The Electron registry accepts CSDSoundObject in both long and short form. The Rust Score reader rejects it at the type attribute. A project or transferred object can therefore become inaccessible even though no runtime is needed for loading.

## What Changes

Model the payload as typed inert text and preserve the common fields, references and ownership. Write the short form used by Electron. Refuse malformed payloads atomically. Report unsupported generation explicitly when an active object needs compilation.

## Capabilities

### Modified Capabilities

- `project-xml` — Read and preserve Electron embedded CSD SoundObjects.

## Impact

Phase 219c affects portable project, Score and standalone loaders and parity tests. No new editor, engine input or host execution.
