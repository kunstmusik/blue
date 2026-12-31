## Why

An intentional editor command needs a session-specific receipt so the application can distinguish a decline from uncertain delivery.

## What Changes

- Send a bounded orchestra or score evaluation only over an installed capable Project Audio connection.
- Check language, identity, protocol limits, response disposition, refusal, cancellation and recovery using the existing native engine.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Evaluation on a managed Project Audio session.

## Impact

Reuse the native project-evaluate-v1 command, session request sequence and serialized worker. No changes to native Csound privileges. Keep ordinary realtime commands separate.
